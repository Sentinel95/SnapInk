// A private, invisible stand-in for the existing SnapInk tray message loop.
// No hotkeys, taskbar icon, settings or real captures.
use std::{ffi::c_void,ptr::null, time::Duration};
#[repr(C)]
#[derive(Default)]
struct Class {
    style:u32, proc:usize, class_extra:i32, window_extra:i32, module:isize,
    icon:isize, cursor:isize, brush:isize, menu:*const u16, name:*const u16,
}
#[repr(C)]
#[derive(Default)]
struct Message { hwnd:isize, id:u32, w:usize, l:isize, time:u32, x:i32, y:i32, private:u32 }
#[link(name="user32")]
unsafe extern "system" {
    fn RegisterClassW(c:*const Class)->u16;
    fn DefWindowProcW(h:isize,m:u32,w:usize,l:isize)->isize;
    fn CreateWindowExW(ex:u32,class:*const u16,name:*const u16,style:u32,x:i32,y:i32,w:i32,h:i32,parent:isize,menu:isize,module:isize,param:*const c_void)->isize;
    fn GetMessageW(msg:*mut Message, hwnd:isize, min:u32,max:u32)->i32;
    fn SetTimer(hwnd:isize,id:usize,millis:u32,cb:usize)->usize;
}
#[link(name="kernel32")]
unsafe extern "system" {fn GetModuleHandleW(name:*const u16)->isize;}
fn main(){
    let name:Vec<u16>="SnapInk.Tray.2\0".encode_utf16().collect();
    let title:Vec<u16>="SnapInk tray\0".encode_utf16().collect();
    unsafe {
        let module=GetModuleHandleW(null());
        let class=Class{module,name:name.as_ptr(),proc:DefWindowProcW as *const () as usize,..Class::default()};
        assert_ne!(RegisterClassW(&class),0,"{}",std::io::Error::last_os_error());
        let hwnd=CreateWindowExW(0x80,class.name,title.as_ptr(),0x80000000,0,0,0,0,0,0,module,null());
        assert_ne!(hwnd,0,"{}",std::io::Error::last_os_error());
        assert_ne!(SetTimer(hwnd,1,30000,0),0);
        let mut msg=Message::default();
        println!("ready");
        while GetMessageW(&mut msg,0,0,0)>0 {
            if msg.id==0x113 {break}
            if msg.id==0x8000+45 && msg.hwnd==hwnd {
                std::thread::sleep(Duration::from_millis(250));
                return
            }
        }
        std::process::exit(2);
    }
}
