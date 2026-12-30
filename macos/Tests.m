// Runs in a separate test process with a real AppKit run loop and a private pasteboard.
#import <AppKit/AppKit.h>
#include <stdbool.h>
#define SNAPINK_TEST_CAPTURE 1
static void testCapture(NSArray<NSString *> *,bool,bool);
#import "Bridge.m"
#include <assert.h>
static int lastAction = -1;
static int savedCount;
static NSRect savedArea;
void snap_action(int code) { lastAction=code; }
void snap_region(int x,int y,int w,int h) {
    savedArea=NSMakeRect(x,y,w,h);
    savedCount++;
}
void snap_result(const char *path,bool read,bool bg) { abort(); }
static void waitForAction(int code) {
    NSDate *until=[NSDate dateWithTimeIntervalSinceNow:3];
    while(lastAction!=code && until.timeIntervalSinceNow>0)
        [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.05]];
    assert(lastAction==code);
}
static void chooseItem(NSMenuItem *selected, int code) {
    assert(selected && selected.target==handler && selected.tag==code);
    lastAction=-1;
    [handler choose:selected];
    waitForAction(code);
}
static OSStatus simulateShortcut(UInt32 identifier) {
    // Send the same Carbon event as a registered shortcut to SnapInk's
    // handler only. No global keyboard input or screen permission needed.
    EventRef event=NULL;
    EventHotKeyID key={'SnIk',identifier};
    assert(CreateEvent(NULL,kEventClassKeyboard,kEventHotKeyPressed,0,kEventAttributeNone,&event)==noErr);
    assert(SetEventParameter(event,kEventParamDirectObject,typeEventHotKeyID,sizeof(key),&key)==noErr);
    OSStatus result=hotKey(NULL,event,NULL);
    ReleaseEvent(event);
    return result;
}

static NSEvent *pointerEvent(NSWindow *panel,NSEventType type,CGFloat x,CGFloat y) {
    return [NSEvent mouseEventWithType:type location:NSMakePoint(x,y) modifierFlags:0
        timestamp:0 windowNumber:panel.windowNumber context:nil eventNumber:0 clickCount:1 pressure:1];
}

// Check the actual menu routing without blocking CI on AppKit menu tracking.
@interface TestStatusMenu : NSMenu
@property(nonatomic) NSInteger openings;
@end
@implementation TestStatusMenu
- (BOOL)popUpMenuPositioningItem:(NSMenuItem *)item atLocation:(NSPoint)point inView:(NSView *)view {
    assert(view==statusItem.button);
    self.openings++;
    return NO;
}
@end
static void checkStatusToggle(NSWindow *w) {
    NSStatusBarButton *button=statusItem.button;
    assert(!statusItem.menu && button.target==handler && button.action==@selector(statusClicked:));
    NSEvent *left=pointerEvent(button.window,NSEventTypeLeftMouseUp,2,2);
    NSEvent *right=pointerEvent(button.window,NSEventTypeRightMouseUp,2,2);
    NSEvent *control=[NSEvent mouseEventWithType:NSEventTypeLeftMouseUp location:NSZeroPoint
        modifierFlags:NSEventModifierFlagControl timestamp:0 windowNumber:button.window.windowNumber
        context:nil eventNumber:0 clickCount:1 pressure:1];
    NSMenu *original=statusMenu;
    TestStatusMenu *probe=[TestStatusMenu new];
    statusMenu=probe;
    for (int i=0;i<4;i++) {
        lastAction=-1;
        [handler handleClick:left];
        assert(lastAction==3 && w.visible && !si_hidden());
        [handler handleClick:right];
        assert(probe.openings==2*i+1 && w.visible && !si_hidden());
        lastAction=-1;
        [handler handleClick:left];
        assert(lastAction==-1 && !w.visible && si_hidden() && statusItem.button==button);
        [handler handleClick:control];
        assert(probe.openings==2*i+2 && !w.visible && si_hidden() && lastAction==-1);
    }
    busy=true;
    [handler handleClick:left];
    assert(lastAction==-1 && !w.visible && si_hidden());
    busy=false;
    statusMenu=original;
    assert(keys[0] && keys[1] && hotHandler);
}

static int captures;
static void testCapture(NSArray<NSString *> *options,bool read,bool bg) {
    assert(!read && bg && !panels && busy);
    NSString *expected=[NSString stringWithFormat:@"-R%d,%d,%d,%d",(int)savedArea.origin.x,(int)savedArea.origin.y,(int)savedArea.size.width,(int)savedArea.size.height];
    assert(options.count==1 && [options.firstObject isEqual:expected]);
    captures++;
}
static void awaitCapture(int count) {
    NSDate *limit=[NSDate dateWithTimeIntervalSinceNow:2];
    while(busy && limit.timeIntervalSinceNow>0)
        [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.02]];
    assert(!busy && captures==count);
}
static void checkFixedSelection(void) {
    // Call only this view's local responders. Never show the panel, enqueue
    // system events or start a screenshot. Intercept only the final screencapture call.
    SnapPanel *panel=[[SnapPanel alloc] initWithContentRect:NSMakeRect(40,80,360,220)
        styleMask:NSWindowStyleMaskBorderless|NSWindowStyleMaskNonactivatingPanel
        backing:NSBackingStoreBuffered defer:NO];
    SnapSelection *selection=[[SnapSelection alloc] initWithFrame:NSMakeRect(0,0,360,220)];
    panel.contentView=selection;
    operation=2;
    wasVisible=false;
    CGFloat x=NSMinX(panel.frame);
    CGFloat top=NSMaxY(NSScreen.screens.firstObject.frame)-NSMinY(panel.frame);
    panels=[NSMutableArray arrayWithObject:panel];
    busy=true;
    [selection mouseDown:pointerEvent(panel,NSEventTypeLeftMouseDown,320,180)];
    [selection mouseDragged:pointerEvent(panel,NSEventTypeLeftMouseDragged,70,40)];
    assert(NSEqualRects(selection.box,NSMakeRect(70,40,250,140)));
    [selection mouseUp:pointerEvent(panel,NSEventTypeLeftMouseUp,70,40)];
    assert(savedCount==1 && NSEqualRects(savedArea,NSMakeRect(x+70,top-180,250,140)));
    awaitCapture(1);
    assert(!busy && !panels && !panel.visible && si_hidden());

    panels=[NSMutableArray arrayWithObject:panel];
    busy=true;
    [selection mouseDown:pointerEvent(panel,NSEventTypeLeftMouseDown,250,50)];
    [selection mouseDragged:pointerEvent(panel,NSEventTypeLeftMouseDragged,-80,350)];
    assert(NSEqualRects(selection.box,NSMakeRect(0,50,250,170)));
    [selection mouseUp:pointerEvent(panel,NSEventTypeLeftMouseUp,-80,350)];
    assert(savedCount==2 && NSEqualRects(savedArea,NSMakeRect(x,top-220,250,170)));
    awaitCapture(2);
    assert(!busy && !panels && !panel.visible && si_hidden());

    panels=[NSMutableArray arrayWithObject:panel];
    busy=true;
    [selection mouseDown:pointerEvent(panel,NSEventTypeLeftMouseDown,40,60)];
    [selection mouseDragged:pointerEvent(panel,NSEventTypeLeftMouseDragged,120,80)];
    NSEvent *escape=[NSEvent keyEventWithType:NSEventTypeKeyDown location:NSZeroPoint
        modifierFlags:0 timestamp:0 windowNumber:panel.windowNumber context:nil
        characters:@"\033" charactersIgnoringModifiers:@"\033" isARepeat:NO keyCode:53];
    [selection keyDown:escape];
    assert(!busy && !panels && savedCount==2 && !panel.visible && si_hidden());
    // A late release must neither overwrite the saved area nor dismiss a
    // new selection session that started before the old event arrived.
    NSEvent *late=pointerEvent(panel,NSEventTypeLeftMouseUp,120,80);
    [selection mouseUp:late];
    assert(!busy && !panels && savedCount==2);
    SnapPanel *next=[[SnapPanel alloc] initWithContentRect:panel.frame styleMask:panel.styleMask
        backing:NSBackingStoreBuffered defer:NO];
    panels=[NSMutableArray arrayWithObject:next];
    busy=true;
    [selection mouseUp:late];
    assert(busy && panels.firstObject==next && savedCount==2 && !next.visible);
    dismissPanels();
    finish();
    operation=0;
}

static void checkWindowSize(NSSize minimum, CGFloat width, CGFloat height) {
    // Offset the display to the left and allow for menu bar and Dock.
    NSRect space=NSMakeRect(-width, 68, width, height-100);
    NSRect start=NSMakeRect(-1060,0,1060,740);
    NSRect frame=fitInitialFrame(start,space,minimum);
    if (space.size.height>=minimum.height && space.size.width>=minimum.width)
        assert(NSContainsRect(space,frame));
    assert(NSMaxY(frame)<=NSMaxY(space));
    assert(frame.size.width>=minimum.width && frame.size.height>=minimum.height);
    assert(NSEqualRects(frame,fitInitialFrame(frame,space,minimum)));
}

static void checkMacScreens(NSWindow *window) {
    NSSize minimum=[window frameRectForContentRect:NSMakeRect(0,0,790,490)].size;
    checkWindowSize(minimum,1024,640);
    checkWindowSize(minimum,1204,753);
    checkWindowSize(minimum,1408,881);
    checkWindowSize(minimum,1637,1024);
    // Read all modes exposed by each connected display. Never switch modes.
    NSUInteger count=0;
    for (NSScreen *screen in NSScreen.screens) {
        CGDirectDisplayID display=[screen.deviceDescription[@"NSScreenNumber"] unsignedIntValue];
        NSArray *modes=CFBridgingRelease(CGDisplayCopyAllDisplayModes(display,NULL));
        for (id value in modes) {
            CGDisplayModeRef mode=(__bridge CGDisplayModeRef)value;
            CGFloat width=CGDisplayModeGetWidth(mode),height=CGDisplayModeGetHeight(mode);
            if (width<=0 || height<=100) continue;
            checkWindowSize(minimum,width,height);
            count++;
        }
    }
    printf("Checked initial frame on all %lu available display modes and four Neo presets.\n",(unsigned long)count);
}

@interface MoveProbe : NSView
@property NSInteger exits;
@property BOOL simulatingResize;
@end
@implementation MoveProbe
- (BOOL)inLiveResize { return self.simulatingResize || [super inLiveResize]; }
- (void)mouseExited:(NSEvent *)event {
    assert(event.type==NSEventTypeMouseExited);
    assert(event.windowNumber==self.window.windowNumber);
    self.exits++;
}
@end

static void checkTitleDrag(NSWindow *w, MoveProbe *probe) {
    NSNotificationCenter *center=NSNotificationCenter.defaultCenter;
    NSInteger before=probe.exits;
    NSWindow *other=[[NSWindow alloc] initWithContentRect:NSMakeRect(0,0,40,40)
        styleMask:NSWindowStyleMaskTitled backing:NSBackingStoreBuffered defer:NO];
    [center postNotificationName:NSWindowWillMoveNotification object:other];
    probe.simulatingResize=YES;
    [center postNotificationName:NSWindowWillMoveNotification object:w];
    probe.simulatingResize=NO;
    assert(probe.exits==before);
    for (int drag=1;drag<=3;drag++) {
        [center postNotificationName:NSWindowWillMoveNotification object:w];
        for (int step=0;step<60;step++)
            [center postNotificationName:NSWindowDidMoveNotification object:w];
        assert(probe.exits==before+drag);
    }
    puts("Title-bar drag passed: one client hover reset per move, unrelated windows and live resizing unaffected.");
}

int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        [NSApp finishLaunching];
        NSWindow *w=[[NSWindow alloc] initWithContentRect:NSMakeRect(80,80,640,420)
            styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable backing:NSBackingStoreBuffered defer:NO];
        MoveProbe *probe=[[MoveProbe alloc] initWithFrame:w.contentView.bounds];
        w.contentView=probe;
        [w makeKeyAndOrderFront:nil];
        checkMacScreens(w);
        si_install((__bridge void *)w.contentView,false);
        checkTitleDrag(w,probe);
        si_menu(1,true,false,false,"Ctrl + Shift + 4","Ctrl + Shift + 5",0);
        assert(statusItem && statusMenu && statusItem.button.image);
        NSMenuItem *header=[statusMenu itemAtIndex:0];
        assert(!header.enabled && [header.title isEqual:@"SnapInk v0.10.6"]);
        NSDictionary *release=@{@"draft":@NO,@"prerelease":@NO,@"tag_name":@"v0.10.12",
            @"assets":@[@{@"state":@"uploaded",@"name":@"SnapInk-v0.10.12-macOS-arm64.dmg"}]};
        assert([newestMacRelease(@[release],@"0.10.6") isEqual:@"0.10.12"]);
        assert([newestMacRelease(@[release],@"0.11.0") isEqual:@"0.11.0"]);
        NSMutableDictionary *other=[release mutableCopy];
        other[@"assets"]=@[@{@"name":@"SnapInk-v0.10.12-Setup-x64.msi",@"state":@"uploaded"}];
        assert([newestMacRelease(@[other],@"0.10.6") isEqual:@"0.10.6"]);
        assert(!newestMacRelease(@{},@"0.10.6"));
        assert(!newestMacRelease(@[@{}],@"0.10.6"));
        other=[release mutableCopy];
        other[@"prerelease"]=@YES;
        assert([newestMacRelease(@[other],@"0.10.6") isEqual:@"0.10.6"]);
        assert([newestMacRelease(@[],@"0.10.6") isEqual:@"0.10.6"]);
        NSMenu *settings=[statusMenu itemWithTitle:@"Settings"].submenu;
        assert([[[settings itemWithTitle:@"Capture mode"].submenu itemWithTitle:@"Fixed region"] state]==NSControlStateValueOn);
        assert([[[settings itemWithTitle:@"Capture + OCR (editor open)"].submenu itemWithTag:23] state]==NSControlStateValueOn);
        NSMenu *ocr=[settings itemWithTitle:@"OCR language"].submenu;
        assert([ocr itemWithTag:100].state==NSControlStateValueOn);
        char *languageJSON=si_languages();
        assert(languageJSON && strstr(languageJSON,"zh-Hans"));
        assert(ocr.numberOfItems==(NSInteger)recognizers().count);
        si_release(languageJSON);
        assert(!si_bind(2,6,52) && !si_bind(0,6,0));
        assert(si_bind(0,7,118));
        UInt32 old=ids[0];
        assert(si_bind(0,7,119));
        assert(si_bind(1,7,118));
        UInt32 active=ids[1];
        assert(!si_bind(1,7,0) && ids[1]==active);
        EventHotKeyRef original=keys[1];
        assert(!si_bind(1,7,119)); // Already bound to the screenshot action.
        assert(keys[1]==original && ids[1]==active);
        si_hide();
        assert(si_hidden() && !w.visible);
        checkStatusToggle(w);
        chooseItem([[settings itemWithTitle:@"Capture mode"].submenu itemWithTag:2],2);
        checkFixedSelection();
        assert(captures==2);
        assert(simulateShortcut(old)==eventNotHandledErr);
        for (int action=0;action<2;action++) {
            lastAction=-1;
            assert(simulateShortcut(ids[action])==noErr);
            waitForAction(action);
            assert(si_hidden() && !w.visible);
        }
        NSMenuItem *chinese=[ocr itemWithTitle:@"Chinese (built in)"];
        chooseItem(chinese,(int)chinese.tag);
        assert(si_hidden() && !w.visible);
        si_menu(1,true,false,false,"Ctrl + Shift + 4","Ctrl + Shift + 5",(int)chinese.tag-100);
        settings=[statusMenu itemWithTitle:@"Settings"].submenu;
        assert([[[settings itemWithTitle:@"OCR language"].submenu itemWithTag:chinese.tag] state]==NSControlStateValueOn);
        for(int i=0;i<4;i++) {
            chooseItem([[settings itemWithTitle:@"Capture mode"].submenu itemWithTag:10+i],10+i);
            for(int action=0;action<2;action++) {
                chooseItem([statusMenu itemAtIndex:4+action],action);
                assert(si_hidden() && !w.visible && NSApp.activationPolicy==NSApplicationActivationPolicyAccessory);
            }
        }
        chooseItem([statusMenu itemWithTag:3],3);
        assert(!si_hidden() && w.visible);
        char *apps=si_viewers();
        assert(apps && strlen(apps)>2);
        si_release(apps);
        unsigned width=900,height=160;
        uint8_t *mask=si_text("SnapInk test 4827",56,900,&width,&height);
        assert(mask && width>200 && height>35);
        uint8_t *pixels=malloc(width*height*4);
        for(unsigned i=0;i<width*height;i++){
            memset(pixels+4*i,255-mask[i],3);pixels[4*i+3]=255;
        }
        assert(!si_ocr(pixels,width,height,-1));
        char *json=si_ocr(pixels,width,height,0);
        assert(json);
        NSArray *regions=[NSJSONSerialization JSONObjectWithData:[NSData dataWithBytes:json length:strlen(json)] options:0 error:NULL];
        assert(regions.count && [regions[0] count]==5);
        NSString *text=regions[0][4];
        assert([text containsString:@"4827"]);
        NSPasteboard *pb=[NSPasteboard pasteboardWithUniqueName];
        assert([pb setString:text forType:NSPasteboardTypeString]);
        assert([[pb stringForType:NSPasteboardTypeString] isEqualToString:text]);
        [pb releaseGlobally];
        si_release(json);si_release(mask);free(pixels);
        si_stop();
        NSInteger exits=probe.exits;
        [NSNotificationCenter.defaultCenter postNotificationName:NSWindowWillMoveNotification object:w];
        assert(!editorMoveObserver && exits==probe.exits);
        assert(!keys[0] && !keys[1] && !hotHandler && !statusItem && !statusMenu);
        puts("Menu, shortcut conflicts, fixed-region drag/clip/cancel, hide/reopen, app selection, text rendering, Vision and private pasteboard checks passed.");
    }
    return 0;
}
