#import <AppKit/AppKit.h>
#import <CoreText/CoreText.h>
#import <Carbon/Carbon.h>
#import <Vision/Vision.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#include <stdbool.h>
#include <time.h>

extern void snap_action(int);
extern void snap_region(int,int,int,int);
extern void snap_result(const char *,bool,bool);

void si_release(void *p) { free(p); }
// Resolve the installed files, including fonts managed by macOS in AssetsV2.
// Do not fetch downloadable fonts or rely on a fixed system font directory.
char *si_font_paths(void) {
    @autoreleasepool {
        NSMutableArray *paths = [NSMutableArray array];
        CTFontRef base = CTFontCreateUIFontForLanguage(kCTFontUIFontSystem, 14, NULL);
        if (!base) return NULL;
        for (NSString *sample in @[@"中", @"あ", @"한", @"ع", @"क", @"ก"]) {
            CTFontRef font = CTFontCreateForString(base, (__bridge CFStringRef)sample,
                                                  CFRangeMake(0, sample.length));
            if (!font) continue;
            NSURL *url = CFBridgingRelease(CTFontCopyAttribute(font, kCTFontURLAttribute));
            CFRelease(font);
            if (url.isFileURL && url.path.length && ![paths containsObject:url.path])
                [paths addObject:url.path];
        }
        CFRelease(base);
        NSData *json = [NSJSONSerialization dataWithJSONObject:paths options:0 error:nil];
        return json ? strndup(json.bytes,json.length) : NULL;
    }
}
void si_time(uint16_t *t) {
    time_t now = time(NULL);
    struct tm local = {0};
    localtime_r(&now,&local);
    t[0] = local.tm_hour; t[1] = local.tm_min; t[2] = local.tm_sec;
}

char *si_choose(int kind) {
    @autoreleasepool {
        bool save = kind==1 || kind==2;
        NSSavePanel *panel = save ? [NSSavePanel savePanel] : [NSOpenPanel openPanel];
        if (save) {
            panel.allowedContentTypes = @[UTTypePNG];
            panel.nameFieldStringValue = kind==2 ? @"SnapInk-translated.png" : @"SnapInk.png";
        } else if (kind==3) {
            panel.title = @"Choose an offline translation model";
            panel.allowedContentTypes = @[[UTType typeWithFilenameExtension:@"gguf"] ?: UTTypeData];
        } else {
            panel.allowedContentTypes = @[UTTypePNG,UTTypeJPEG,UTTypeBMP,UTTypeWebP];
        }
        if ([panel runModal] != NSModalResponseOK) return NULL;
        return strdup(panel.URL.fileSystemRepresentation);
    }
}

char *si_viewers(void) {
    @autoreleasepool {
        NSWorkspace *ws = NSWorkspace.sharedWorkspace;
        NSArray *urls = [ws URLsForApplicationsToOpenContentType:UTTypePNG];
        NSMutableArray *result = [NSMutableArray array];
        NSMutableSet *seen = [NSMutableSet set];
        for (NSURL *url in urls) {
            NSString *label = [NSFileManager.defaultManager displayNameAtPath:url.path].stringByDeletingPathExtension;
            if (label.length && ![seen containsObject:label] && ![url isEqual:NSBundle.mainBundle.bundleURL]) {
                [result addObject:@[label,url.path]];
                [seen addObject:label];
            }
        }
        [result sortUsingComparator:^NSComparisonResult(NSArray *a,NSArray *b) {
            return [a[0] localizedCaseInsensitiveCompare:b[0]];
        }];
        NSData *json = [NSJSONSerialization dataWithJSONObject:result options:0 error:NULL];
        return json ? strdup([[NSString alloc] initWithData:json encoding:NSUTF8StringEncoding].UTF8String) : NULL;
    }
}

uint8_t *si_text(const char *value,int size,unsigned wrap,unsigned *w,unsigned *h) {
    @autoreleasepool {
        NSString *text = [NSString stringWithUTF8String:value];
        if (!text.length || !wrap || size<=0 || *h==0) return NULL;
        NSFont *font = [NSFont systemFontOfSize:size weight:NSFontWeightSemibold];
        if (ceil(font.ascender-font.descender)>*h) return NULL;
        NSDictionary *attrs = @{NSFontAttributeName:font,NSForegroundColorAttributeName:NSColor.whiteColor};
        NSStringDrawingOptions opts = NSStringDrawingUsesLineFragmentOrigin | NSStringDrawingUsesFontLeading;
        NSSize needed = [text boundingRectWithSize:NSMakeSize(wrap,CGFLOAT_MAX) options:opts attributes:attrs].size;
        if (ceil(needed.width)>*w || ceil(needed.height)>*h || needed.width<=0 || needed.height<=0) return NULL;
        *w = MIN(*w,ceil(needed.width)+2);
        *h = MIN(*h,ceil(needed.height)+2);
        uint8_t *mask = calloc((size_t)*w,*h);
        if (!mask) return NULL;
        CGColorSpaceRef gray = CGColorSpaceCreateDeviceGray();
        CGContextRef ctx = CGBitmapContextCreate(mask,*w,*h,8,*w,gray,(CGBitmapInfo)kCGImageAlphaNone);
        CGColorSpaceRelease(gray);
        if (!ctx) { free(mask); return NULL; }
        [NSGraphicsContext saveGraphicsState];
        NSGraphicsContext.currentContext = [NSGraphicsContext graphicsContextWithCGContext:ctx flipped:NO];
        [text drawWithRect:NSMakeRect(0,0,wrap,*h) options:opts attributes:attrs];
        [NSGraphicsContext restoreGraphicsState];
        CGContextRelease(ctx);
        return mask;
    }
}

// Use the same ordered list for the menu bar, preferences and Vision jobs.
static NSArray<NSArray<NSString *> *> *recognizers(void) {
    static NSArray *choices;
    static dispatch_once_t once;
    dispatch_once(&once, ^{
        VNRecognizeTextRequest *request=[VNRecognizeTextRequest new];
        request.recognitionLevel=VNRequestTextRecognitionLevelAccurate;
        NSLocale *locale=[[NSLocale alloc] initWithLocaleIdentifier:@"en"];
        NSMutableArray *entries=[NSMutableArray array];
        for (NSString *code in [request supportedRecognitionLanguagesAndReturnError:NULL]) {
            NSString *label=[code hasPrefix:@"zh-Hans"] ? @"Chinese (built in)" :
                ([locale localizedStringForLocaleIdentifier:code] ?: code);
            [entries addObject:@[code,label]];
        }
        [entries sortUsingComparator:^NSComparisonResult(NSArray *a,NSArray *b) {
            return [a[1] localizedCaseInsensitiveCompare:b[1]];
        }];
        [entries insertObject:@[@"",@"Auto"] atIndex:0];
        choices=[entries copy];
    });
    return choices;
}
static char *jsonString(NSArray *values) {
    NSData *data=[NSJSONSerialization dataWithJSONObject:values options:0 error:NULL];
    if (!data) return NULL;
    return strdup([[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding].UTF8String);
}
char *si_languages(void) {
    @autoreleasepool { return jsonString(recognizers()); }
}
char *si_ocr(const uint8_t *rgba,unsigned w,unsigned h,int language) {
    @autoreleasepool {
        if (!w || !h || language<0 || (NSUInteger)language>=recognizers().count) return NULL;
        CGColorSpaceRef rgb = CGColorSpaceCreateDeviceRGB();
        CGDataProviderRef provider = CGDataProviderCreateWithData(NULL,rgba,(size_t)w*h*4,NULL);
        CGImageRef img = CGImageCreate(w,h,8,32,w*4,rgb,kCGImageAlphaLast | kCGBitmapByteOrder32Big,
            provider,NULL,false,kCGRenderingIntentDefault);
        CGColorSpaceRelease(rgb); CGDataProviderRelease(provider);
        if (!img) return NULL;
        VNRecognizeTextRequest *request = [VNRecognizeTextRequest new];
        request.recognitionLevel = VNRequestTextRecognitionLevelAccurate;
        request.usesLanguageCorrection = YES;
        request.automaticallyDetectsLanguage = language==0;
        if (language) request.recognitionLanguages = @[recognizers()[language][0]];
        // The default 1/32 threshold drops ordinary labels in full-screen captures.
        request.minimumTextHeight = MIN(1.0/32, 8.0/h);
        VNImageRequestHandler *reader = [[VNImageRequestHandler alloc] initWithCGImage:img options:@{}];
        CGImageRelease(img);
        NSError *error=nil;
        if (![reader performRequests:@[request] error:&error]) {
            // Some virtual Macs have no usable GPU or Neural Engine. Retry
            // locally on the CPU, using the multilingual macOS 13 revision.
            if (getenv("GITHUB_ACTIONS")) NSLog(@"Vision request failed: %@", error);
            VNRecognizeTextRequest *cpu = [VNRecognizeTextRequest new];
            cpu.revision = VNRecognizeTextRequestRevision3;
            cpu.recognitionLevel = request.recognitionLevel;
            cpu.usesLanguageCorrection = request.usesLanguageCorrection;
            cpu.minimumTextHeight = request.minimumTextHeight;
            cpu.automaticallyDetectsLanguage = request.automaticallyDetectsLanguage;
            if (language) cpu.recognitionLanguages = request.recognitionLanguages;
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
            cpu.usesCPUOnly = YES;
#pragma clang diagnostic pop
            error = nil;
            if (![reader performRequests:@[cpu] error:&error]) {
                if (getenv("GITHUB_ACTIONS")) NSLog(@"Vision CPU retry failed: %@", error);
                return NULL;
            }
            request = cpu;
        }
        NSMutableArray *lines=[NSMutableArray array];
        for (VNRecognizedTextObservation *item in request.results) {
            NSString *line = [item topCandidates:1].firstObject.string;
            if (!line.length) continue;
            // Vision uses normalized lower-left coordinates. SnapInk uses top-left pixels.
            CGRect box=item.boundingBox;
            int x=MAX(0,floor(CGRectGetMinX(box)*w));
            int y=MAX(0,floor((1-CGRectGetMaxY(box))*h));
            int right=MIN(w,ceil(CGRectGetMaxX(box)*w));
            int bottom=MIN(h,ceil((1-CGRectGetMinY(box))*h));
            if (x<right && y<bottom) [lines addObject:@[@(x),@(y),@(right-x),@(bottom-y),line]];
        }
        return jsonString(lines);
    }
}

// A per-user login item passes --tray so normal Finder launches still open the editor.
int si_login(int change) {
    @autoreleasepool {
        NSFileManager *fm=NSFileManager.defaultManager;
        NSURL *base = [[fm URLsForDirectory:NSLibraryDirectory inDomains:NSUserDomainMask].firstObject URLByAppendingPathComponent:@"LaunchAgents"];
        NSString *label=@"io.github.Sentinel95.SnapInk.login";
        NSURL *path=[base URLByAppendingPathComponent:[label stringByAppendingString:@".plist"]];
        NSURL *exe=NSBundle.mainBundle.executableURL;
        if (!exe) return -1;
        NSArray *args=@[exe.path,@"--tray"];
        if (change<0) return [[[NSDictionary dictionaryWithContentsOfURL:path] objectForKey:@"ProgramArguments"] isEqual:args];
        if (!change) return (![fm fileExistsAtPath:path.path] || [fm removeItemAtURL:path error:NULL]) ? 0 : -1;
        if ([exe.path containsString:@"/AppTranslocation/"] || [exe.path hasPrefix:@"/Volumes/"]) return -1;
        NSDictionary *entry=@{@"Label":label,@"ProgramArguments":args,@"RunAtLoad":@YES,@"LimitLoadToSessionType":@"Aqua"};
        if (![fm createDirectoryAtURL:base withIntermediateDirectories:YES attributes:nil error:NULL]) return -1;
        return [entry writeToURL:path atomically:YES] ? 1 : -1;
    }
}

static __weak NSWindow *editor;
static NSStatusItem *statusItem;
static NSMenu *statusMenu;
static NSMenuItem *messageItem;
static bool hidden, busy, wasVisible, background;
static EventHotKeyRef keys[2];
static EventHandlerRef hotHandler;
static uint32_t ids[2], keyCounter;

static void showEditor(void) {
    hidden=false;
    editor.alphaValue=1;
    [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
    [NSApp unhide:nil];
    [NSApp activateIgnoringOtherApps:YES];
    if (editor.miniaturized) [editor deminiaturize:nil];
    [editor makeKeyAndOrderFront:nil];
}
bool si_hidden(void) { return hidden || editor.miniaturized || NSApp.hidden; }
void si_hide(void) {
    hidden=true;
    editor.alphaValue=0;
    [editor orderOut:nil];
    [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
}
void si_feedback(const char *s) {
    @autoreleasepool {
        NSString *message=[NSString stringWithUTF8String:s];
        dispatch_async(dispatch_get_main_queue(), ^{
            messageItem.title=message;
            messageItem.hidden=NO;
            statusItem.button.toolTip=message;
        });
    }
}
#import "Updates.h"
static void fire(int code) {
    dispatch_async(dispatch_get_main_queue(), ^{
        if (code==3) showEditor();
        if (code==4 && hidden) { [NSApp terminate:nil]; return; }
        snap_action(code);
    });
}
@interface SnapMenu : NSObject
@end
@implementation SnapMenu
- (void)handleClick:(NSEvent *)event {
    NSStatusBarButton *button=statusItem.button;
    if (event.type==NSEventTypeRightMouseUp || (event.modifierFlags & NSEventModifierFlagControl)) {
        NSRect bounds=button.bounds;
        NSPoint anchor=NSMakePoint(NSMinX(bounds),button.isFlipped ? NSMaxY(bounds) : NSMinY(bounds));
        [button highlight:YES];
        [statusMenu popUpMenuPositioningItem:nil atLocation:anchor inView:button];
        [button highlight:NO];
        return;
    }
    // AppKit can change focus before delivering the click. Use the window's
    // visibility and apply the toggle immediately on the main thread.
    if (!editor || busy || editor.attachedSheet || NSApp.modalWindow) return;
    if (si_hidden() || !editor.visible) {
        showEditor();
        snap_action(3);
    } else {
        si_hide();
    }
}
- (void)statusClicked:(NSStatusBarButton *)sender {
    [self handleClick:NSApp.currentEvent];
}
- (void)choose:(NSMenuItem *)sender {
    if (sender.tag==6) { checkUpdates(YES); return; }
    if (sender.tag==7) {
        [NSUserDefaults.standardUserDefaults setBool:!alertsOn() forKey:@"UpdateAlerts"];
        sender.state=alertsOn() ? NSControlStateValueOn : NSControlStateValueOff;
        scheduleUpdates();
        return;
    }
    fire((int)sender.tag);
}
@end
static SnapMenu *handler;
static NSMenuItem *item(NSMenu *menu,NSString *label,int tag,BOOL selected) {
    NSMenuItem *i=[menu addItemWithTitle:label action:@selector(choose:) keyEquivalent:@""];
    i.target=handler; i.tag=tag;
    i.state=selected ? NSControlStateValueOn : NSControlStateValueOff;
    return i;
}
static NSMenu *submenu(NSMenu *menu,NSString *label) {
    NSMenuItem *root=[menu addItemWithTitle:label action:nil keyEquivalent:@""];
    root.submenu=[[NSMenu alloc] initWithTitle:label];
    return root.submenu;
}
void si_menu(int mode,bool preview,bool readPreview,bool startup,const char *label,const char *other,int language) {
    NSMenu *menu=[NSMenu new];
    NSMenuItem *header=[menu addItemWithTitle:[@"SnapInk v" stringByAppendingString:installedVersion()] action:nil keyEquivalent:@""];
    header.enabled=NO;
    header.tag=-1;
    [menu addItem:NSMenuItem.separatorItem];
    item(menu,@"Open SnapInk",3,NO);
    [menu addItem:NSMenuItem.separatorItem];
    item(menu,[NSString stringWithFormat:@"Capture     %s",label],0,NO);
    item(menu,[NSString stringWithFormat:@"Capture + OCR     %s",other],1,NO);
    messageItem=[menu addItemWithTitle:@"" action:nil keyEquivalent:@""];
    messageItem.hidden=YES;
    NSMenu *settings=submenu(menu,@"Settings");
    NSMenu *modes=submenu(settings,@"Capture mode");
    NSArray *names=@[@"Free capture",@"Fixed region",@"App window",@"Full screen"];
    for(int i=0;i<4;i++) item(modes,names[i],10+i,i==mode);
    item(modes,@"Set fixed region...",2,NO);
    for(int i=0;i<2;i++) {
        NSMenu *outputs=submenu(settings,i ? @"Capture + OCR (editor open)" : @"Screenshot (editor open)");
        BOOL p=i ? readPreview : preview;
        item(outputs,@"Preview in editor",20+2*i,p);
        item(outputs,i ? @"Copy text to clipboard" : @"Copy image to clipboard",21+2*i,!p);
    }
    NSMenu *ocr=submenu(settings,@"OCR language");
    int index=0;
    for (NSArray *entry in recognizers()) {
        item(ocr,entry[1],100+index,index==language);
        index++;
    }
    [settings addItem:NSMenuItem.separatorItem];
    item(settings,@"Start in background at login",5,startup);
    item(settings,@"Notify me of updates",7,alertsOn());
    item(settings,@"Check for updates",6,NO);
    [menu addItem:NSMenuItem.separatorItem];
    item(menu,@"Quit SnapInk",4,NO);
    // Assigning statusItem.menu would intercept left clicks too.
    statusMenu=menu;
}
static OSStatus hotKey(EventHandlerCallRef handlerRef,EventRef event,void *context) {
    EventHotKeyID key={0};
    if(GetEventParameter(event,kEventParamDirectObject,typeEventHotKeyID,NULL,sizeof(key),NULL,&key)!=noErr ||
        key.signature!='SnIk') return eventNotHandledErr;
    for(int i=0;i<2;i++) if(keys[i] && ids[i]==key.id) { fire(i); return noErr; }
    return eventNotHandledErr;
}
bool si_bind(int i,unsigned mods,unsigned key) {
    static const unsigned digits[]={29,18,19,20,21,23,22,26,28,25};
    static const unsigned letters[]={0,11,8,2,14,3,5,4,34,38,40,37,46,45,31,35,12,15,1,17,32,9,13,7,16,6};
    static const unsigned functions[]={122,120,99,118,96,97,98,100,101,109,103};
    unsigned code;
    if(i<0||i>1||!hotHandler) return false;
    if(key>='0'&&key<='9') code=digits[key-'0'];
    else if(key>='A'&&key<='Z') code=letters[key-'A'];
    else if(key>=112&&key<=122) code=functions[key-112];
    else return false;
    unsigned flags=(mods&1 ? optionKey:0)|(mods&2 ? controlKey:0)|(mods&4 ? shiftKey:0)|(mods&8 ? cmdKey:0);
    EventHotKeyRef next=NULL;
    EventHotKeyID identifier={'SnIk',++keyCounter};
    if(RegisterEventHotKey(code,flags,identifier,GetApplicationEventTarget(),0,&next)!=noErr) return false;
    if(keys[i]) UnregisterEventHotKey(keys[i]);
    keys[i]=next; ids[i]=identifier.id;
    return true;
}

// Use points, not backing pixels. Larger Text and the Dock can leave less
// room than the default 1060 x 710 content area plus the window title bar.
static NSRect fitInitialFrame(NSRect frame, NSRect usable, NSSize minimum) {
    if (NSIsEmptyRect(usable)) return frame;
    frame.size.width = MAX(minimum.width, MIN(frame.size.width, usable.size.width));
    frame.size.height = MAX(minimum.height, MIN(frame.size.height, usable.size.height));
    frame.origin.x = MAX(NSMinX(usable), MIN(NSMinX(frame), NSMaxX(usable)-frame.size.width));
    frame.origin.y = MIN(NSMaxY(usable)-frame.size.height, MAX(NSMinY(frame), NSMinY(usable)));
    return frame;
}

// AppKit moves the window surface. Clear the winit view's cached pointer
// once at the start so raw drag deltas don't keep requesting egui frames.
// No event monitor or paint suppression: resizing, Retina changes and
// Option-dragging inside the canvas continue through their normal paths.
static id editorMoveObserver;
static void observeEditorMoves(NSView *view) {
    NSNotificationCenter *center=NSNotificationCenter.defaultCenter;
    if (editorMoveObserver) {
        [center removeObserver:editorMoveObserver];
        editorMoveObserver=nil;
    }
    if (!view.window) return;
    __weak NSView *weakView=view;
    editorMoveObserver=[center addObserverForName:NSWindowWillMoveNotification
        object:view.window queue:nil usingBlock:^(NSNotification *note) {
            NSView *client=weakView;
            if (!client || client.window!=note.object || client.inLiveResize) return;
            NSEvent *exitEvent=[NSEvent enterExitEventWithType:NSEventTypeMouseExited
                location:NSZeroPoint modifierFlags:0 timestamp:NSProcessInfo.processInfo.systemUptime
                windowNumber:client.window.windowNumber context:nil eventNumber:0
                trackingNumber:0 userData:NULL];
            if (exitEvent) [client mouseExited:exitEvent];
        }];
}

void si_install(void *view,bool quiet) {
    editor=[(__bridge NSView *)view window];
    NSScreen *screen=editor.screen ?: NSScreen.mainScreen;
    NSRect minimum=[editor frameRectForContentRect:NSMakeRect(0,0,790,490)];
    NSRect fitted=fitInitialFrame(editor.frame,screen.visibleFrame,minimum.size);
    if (!NSEqualRects(editor.frame,fitted)) [editor setFrame:fitted display:NO];
    observeEditorMoves((__bridge NSView *)view);
    handler=[SnapMenu new];
    statusItem=[NSStatusBar.systemStatusBar statusItemWithLength:NSSquareStatusItemLength];
    statusItem.button.image=[NSImage imageWithSystemSymbolName:@"viewfinder" accessibilityDescription:@"SnapInk"];
    statusItem.button.toolTip=@"SnapInk — Click to show or hide. Right-click for options.";
    statusItem.button.target=handler;
    statusItem.button.action=@selector(statusClicked:);
    [statusItem.button sendActionOn:NSEventMaskLeftMouseUp | NSEventMaskRightMouseUp];
    EventTypeSpec spec={kEventClassKeyboard,kEventHotKeyPressed};
    InstallApplicationEventHandler(hotKey,1,&spec,NULL,&hotHandler);
    if(quiet) si_hide();
#ifndef SNAPINK_TEST_CAPTURE
    scheduleUpdates();
#endif
}
void si_stop(void) {
    observeEditorMoves(nil);
    [updateTimer invalidate]; updateTimer=nil;
    for(int i=0;i<2;i++) if(keys[i]) {UnregisterEventHotKey(keys[i]);keys[i]=NULL;}
    if(hotHandler) {RemoveEventHandler(hotHandler);hotHandler=NULL;}
    if(statusItem) [NSStatusBar.systemStatusBar removeStatusItem:statusItem];
    statusItem=nil; statusMenu=nil; messageItem=nil; handler=nil;
}

// Stored rectangles are in Quartz display points, independent of Retina pixel scale.
static NSMutableArray<NSPanel *> *panels;
static int operation;
static void finish(void) {
    busy=false;
    if (wasVisible && !si_hidden()) showEditor();
}
static void capture(NSArray<NSString *> *options) {
#ifdef SNAPINK_TEST_CAPTURE
    testCapture(options,operation==1,background||si_hidden());
    finish();
    return;
#endif
    NSString *name=[NSUUID.UUID.UUIDString stringByAppendingPathExtension:@"png"];
    NSString *path=[NSTemporaryDirectory() stringByAppendingPathComponent:name];
    NSTask *task=[NSTask new];
    task.executableURL=[NSURL fileURLWithPath:@"/usr/sbin/screencapture"];
    task.arguments=[[@[@"-x",@"-t",@"png"] arrayByAddingObjectsFromArray:options] arrayByAddingObject:path];
    task.terminationHandler=^(NSTask *completed) {
        dispatch_async(dispatch_get_main_queue(), ^{
            if (completed.terminationStatus==0 && [NSFileManager.defaultManager fileExistsAtPath:path]) {
                snap_result(path.fileSystemRepresentation,operation==1,background||si_hidden());
            } else {
                [NSFileManager.defaultManager removeItemAtPath:path error:NULL];
                if (![options containsObject:@"-i"]) snap_result(NULL,false,false);
                else si_feedback("Capture canceled");
            }
            finish();
        });
    };
    if (![task launchAndReturnError:NULL]) {snap_result(NULL,false,false);finish();}
}
static void region(int x,int y,int w,int h) {
    capture(@[[NSString stringWithFormat:@"-R%d,%d,%d,%d",x,y,w,h]]);
}
static void dismissPanels(void) {
    for(NSPanel *p in panels) [p orderOut:nil];
    panels=nil;
    [NSCursor.arrowCursor set];
}
@interface SnapPanel : NSPanel
@end
@implementation SnapPanel
- (BOOL)canBecomeKeyWindow {return YES;}
@end
@interface SnapSelection : NSView
@property NSPoint start;
@property NSRect box;
@end
@implementation SnapSelection
- (BOOL)acceptsFirstResponder {return YES;}
- (BOOL)acceptsFirstMouse:(NSEvent *)event {return YES;}
- (void)resetCursorRects {[self addCursorRect:self.bounds cursor:NSCursor.crosshairCursor];}
- (void)drawRect:(NSRect)dirty {
    [[NSColor colorWithWhite:0 alpha:0.34] setFill];NSRectFill(self.bounds);
    if (!NSIsEmptyRect(self.box)) {
        [[NSColor clearColor] setFill]; NSRectFillUsingOperation(self.box,NSCompositingOperationCopy);
        [[NSColor whiteColor] setStroke]; [NSBezierPath strokeRect:self.box];
    }
    [@"Drag to capture and save region    /    Esc to cancel" drawAtPoint:NSMakePoint(28,34)
        withAttributes:@{NSForegroundColorAttributeName:NSColor.whiteColor,NSFontAttributeName:[NSFont boldSystemFontOfSize:18]}];
}
- (void)mouseDown:(NSEvent *)event { self.start=event.locationInWindow; }
- (void)mouseDragged:(NSEvent *)event {
    NSPoint a=self.start,b=event.locationInWindow;
    self.box=NSIntersectionRect(self.bounds,NSMakeRect(MIN(a.x,b.x),MIN(a.y,b.y),fabs(a.x-b.x),fabs(a.y-b.y)));
    self.needsDisplay=YES;
}
- (void)rightMouseDown:(NSEvent *)event {dismissPanels();finish();}
- (void)keyDown:(NSEvent *)event {if(event.keyCode==53){dismissPanels();finish();}}
- (void)mouseUp:(NSEvent *)event {
    // A release can arrive after Escape or after a new set of panels opens.
    if (!busy || ![self.window isKindOfClass:NSPanel.class] || ![panels containsObject:(NSPanel *)self.window]) return;
    [self mouseDragged:event];
    NSRect box=NSIntegralRect([self.window convertRectToScreen:self.box]);
    int x=box.origin.x,y=NSMaxY(NSScreen.screens.firstObject.frame)-NSMaxY(box);
    int w=box.size.width,h=box.size.height;
    dismissPanels();
    if (w<2||h<2) {finish();return;}
    snap_region(x,y,w,h);
    // Both Set area and first-use selection deliver the new rectangle once.
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW,120*NSEC_PER_MSEC),dispatch_get_main_queue(),^{region(x,y,w,h);});
}
@end

static void selectRegion(void) {
    panels=[NSMutableArray array];
    [NSApp activateIgnoringOtherApps:YES];
    for(NSScreen *screen in NSScreen.screens) {
        NSPanel *p=[[SnapPanel alloc] initWithContentRect:screen.frame styleMask:NSWindowStyleMaskBorderless|NSWindowStyleMaskNonactivatingPanel backing:NSBackingStoreBuffered defer:NO];
        p.level=NSScreenSaverWindowLevel; p.opaque=NO;p.backgroundColor=NSColor.clearColor;
        p.hasShadow=NO; p.hidesOnDeactivate=NO;
        p.collectionBehavior=NSWindowCollectionBehaviorCanJoinAllSpaces|NSWindowCollectionBehaviorFullScreenAuxiliary;
        p.contentView=[[SnapSelection alloc] initWithFrame:NSMakeRect(0,0,screen.frame.size.width,screen.frame.size.height)];
        [panels addObject:p];
        [p makeKeyAndOrderFront:nil];
        [p makeFirstResponder:p.contentView];
    }
}
void si_begin(int action,int mode,const int *area) {
    if (busy) return;
    busy=true; operation=action;
    background=si_hidden(); wasVisible=editor.visible&&!background;
    int x=area[0],y=area[1],w=area[2],h=area[3];
    dispatch_async(dispatch_get_main_queue(), ^{
        if (!CGPreflightScreenCaptureAccess() && !CGRequestScreenCaptureAccess()) {
            snap_result(NULL,false,false);
            NSAlert *alert=[NSAlert new];
            alert.messageText=@"Allow SnapInk to capture your screen";
            alert.informativeText=@"Enable SnapInk in System Settings under Privacy & Security and Screen Recording, then quit and reopen SnapInk.";
            [alert addButtonWithTitle:@"Open Settings"];
            [alert addButtonWithTitle:@"Cancel"];
            if([alert runModal]==NSAlertFirstButtonReturn)
                [NSWorkspace.sharedWorkspace openURL:[NSURL URLWithString:@"x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture"]];
            busy=false; return;
        }
        if (wasVisible) [editor orderOut:nil];
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW,180*NSEC_PER_MSEC),dispatch_get_main_queue(),^{
            if(action==2 || mode==1){
                NSRect saved=NSMakeRect(x,NSMaxY(NSScreen.screens.firstObject.frame)-y-h,w,h);
                BOOL fits=NO;
                for (NSScreen *screen in NSScreen.screens) if (NSContainsRect(screen.frame,saved)) fits=YES;
                if(action==2 || w<=0 || h<=0 || !fits) selectRegion();
                else region(x,y,w,h);
            } else if(mode==0) capture(@[@"-i",@"-s"]);
            else if(mode==2) capture(@[@"-i",@"-w",@"-o"]);
            else capture(@[@"-m"]);
        });
    });
}
