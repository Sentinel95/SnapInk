// Runs in a separate test process with a real AppKit run loop and a private pasteboard.
#import "Bridge.m"
#include <assert.h>
static int lastAction = -1;
void snap_action(int code) { lastAction=code; }
void snap_region(int x,int y,int w,int h) { abort(); }
void snap_result(const char *path,bool read,bool bg) { abort(); }
static void chooseItem(NSMenuItem *selected, int code) {
    assert(selected);
    lastAction=-1;
    [handler choose:selected];
    NSDate *until=[NSDate dateWithTimeIntervalSinceNow:3];
    while(lastAction!=code && until.timeIntervalSinceNow>0)
        [NSRunLoop.currentRunLoop runUntilDate:[NSDate dateWithTimeIntervalSinceNow:0.05]];
    assert(lastAction==code);
}

int main(void) {
    @autoreleasepool {
        [NSApplication sharedApplication];
        [NSApp finishLaunching];
        NSWindow *w=[[NSWindow alloc] initWithContentRect:NSMakeRect(80,80,640,420)
            styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable backing:NSBackingStoreBuffered defer:NO];
        [w makeKeyAndOrderFront:nil];
        si_install((__bridge void *)w.contentView,false);
        si_menu(1,true,false,false,"Ctrl + Shift + 4","Ctrl + Shift + 5",0);
        assert(statusItem && statusItem.menu && statusItem.button.image);
        NSMenu *settings=[statusItem.menu itemWithTitle:@"Settings"].submenu;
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
        assert(si_bind(0,7,119));
        si_hide();
        assert(si_hidden() && !w.visible);
        NSMenuItem *chinese=[ocr itemWithTitle:@"Chinese (built in)"];
        chooseItem(chinese,(int)chinese.tag);
        assert(si_hidden() && !w.visible);
        si_menu(1,true,false,false,"Ctrl + Shift + 4","Ctrl + Shift + 5",(int)chinese.tag-100);
        settings=[statusItem.menu itemWithTitle:@"Settings"].submenu;
        assert([[[settings itemWithTitle:@"OCR language"].submenu itemWithTag:chinese.tag] state]==NSControlStateValueOn);
        for(int i=0;i<4;i++) {
            chooseItem([[settings itemWithTitle:@"Capture mode"].submenu itemWithTag:10+i],10+i);
            for(int action=0;action<2;action++) {
                chooseItem([statusItem.menu itemWithTag:action],action);
                assert(si_hidden() && !w.visible && NSApp.activationPolicy==NSApplicationActivationPolicyAccessory);
            }
        }
        chooseItem([statusItem.menu itemWithTag:3],3);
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
        assert(!keys[0] && !hotHandler && !statusItem);
        puts("Menu, shortcuts, hide/reopen, app selection, text rendering, Vision and private pasteboard checks passed.");
    }
    return 0;
}
