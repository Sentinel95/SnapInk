// Immediate, per-user MSI action. No elevation, process termination or name-only matching.
use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};

#[link(name = "msi")]
unsafe extern "system" {
    fn MsiGetTargetPathW(session:u32, id:*const u16, buf:*mut u16, len:*mut u32)->u32;
    fn MsiCreateRecord(fields:u32)->u32;
    fn MsiRecordSetStringW(record:u32, field:u32, value:*const u16)->u32;
    fn MsiProcessMessage(session:u32, kind:u32, record:u32)->i32;
    fn MsiCloseHandle(handle:u32)->u32;
}
#[link(name = "user32")]
unsafe extern "system" {
    fn FindWindowExW(parent:isize, after:isize, class:*const u16, title:*const u16)->isize;
    fn GetWindowThreadProcessId(hwnd:isize, pid:*mut u32)->u32;
    fn PostMessageW(hwnd:isize, msg:u32, w:usize, l:isize)->i32;
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetFinalPathNameByHandleW(handle:isize,buf:*mut u16,len:u32,flags:u32)->u32;
    fn OpenProcess(access:u32, inherit:i32, pid:u32)->isize;
    fn QueryFullProcessImageNameW(handle:isize, flags:u32, buf:*mut u16, len:*mut u32)->i32;
    fn WaitForSingleObject(handle:isize, millis:u32)->u32;
    fn CloseHandle(handle:isize)->i32;
}

fn wide(s:&str)->Vec<u16>{s.encode_utf16().chain([0]).collect()}
const EXIT:u32=0x8000+45; // tray::EXIT, supported by existing installations

fn close_installed(target:&std::path::Path, timeout:u32)->bool {
    use std::os::windows::io::AsRawHandle;
    let mut native=vec![0u16;32768];
    let file=match std::fs::File::open(target){
        Ok(file)=>file,
        Err(e)=>return e.kind()==std::io::ErrorKind::NotFound,
    };
    // Use NT volume names on both sides, including redirected user profiles.
    let size=unsafe{GetFinalPathNameByHandleW(file.as_raw_handle() as isize,native.as_mut_ptr(),native.len() as u32,2 | 8)} as usize;
    if size==0 || size>=native.len(){return false}
    let target=PathBuf::from(OsString::from_wide(&native[..size]));
    let class=wide("SnapInk.Tray.2");
    let title=wide("SnapInk tray");
    let mut after=0;
    let mut buf=vec![0u16;32768];
    unsafe {
        loop {
            let hwnd=FindWindowExW(0,after,class.as_ptr(),title.as_ptr());
            if hwnd==0 {return true}
            after=hwnd;
            let mut pid=0;
            if GetWindowThreadProcessId(hwnd,&mut pid)==0 {continue}
            let handle=OpenProcess(0x100000 | 0x1000,0,pid); // synchronize and query limited
            // A tray in a different security context may not belong to this
            // install. Never signal it or block unrelated copies. InstallValidate
            // still checks the actual target for any remaining file locks.
            if handle==0 {continue}
            let mut len=buf.len() as u32;
            let read=QueryFullProcessImageNameW(handle,1,buf.as_mut_ptr(),&mut len)!=0;
            let matches=read && PathBuf::from(OsString::from_wide(&buf[..len as usize]))
                .as_os_str().eq_ignore_ascii_case(target.as_os_str());
            let mut ok=true;
            if matches {
                let mut current=0;
                GetWindowThreadProcessId(hwnd,&mut current);
                if current==pid {PostMessageW(hwnd,EXIT,0,0);}
                ok=WaitForSingleObject(handle,timeout)==0;
            }
            CloseHandle(handle);
            if !ok {return false}
            if matches {after=0;} // the previous window no longer exists
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn CloseSnapInk(session:u32)->u32 {
    let mut buf=vec![0u16;32768];
    let mut len=buf.len() as u32;
    unsafe {
        if MsiGetTargetPathW(session,wide("INSTALLFOLDER").as_ptr(),buf.as_mut_ptr(),&mut len)!=0 || len==0 {return 1603}
        let dir=PathBuf::from(OsString::from_wide(&buf[..len as usize]));
        if !dir.is_absolute(){return 1603}
        while !close_installed(&dir.join("SnapInk.exe"),10000) {
            let record=MsiCreateRecord(0);
            if record==0 {return 1603}
            let message=wide("SnapInk is still running. Finish any capture, close open dialogs, then choose Exit SnapInk from the tray and click Retry. Cancel stops setup without replacing files.");
            MsiRecordSetStringW(record,0,message.as_ptr());
            // INSTALLMESSAGE_USER | MB_RETRYCANCEL | MB_ICONWARNING. Fail closed in silent mode.
            let result=MsiProcessMessage(session,0x03000035,record);
            MsiCloseHandle(record);
            if result!=4 {return 1602}
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command,Stdio};
    use std::io::{BufRead,BufReader};
    #[test]
    fn running_and_portable() {
        let exe=std::env::current_exe().unwrap().with_file_name("fixture.exe");
        let mut child=Command::new(&exe).stdout(Stdio::piped()).spawn().unwrap();
        let mut ready=String::new();
        BufReader::new(child.stdout.take().unwrap()).read_line(&mut ready).unwrap();
        assert_eq!(ready.trim(),"ready");
        assert!(close_installed(&std::env::current_exe().unwrap(),100));
        assert!(child.try_wait().unwrap().is_none());
        assert!(!close_installed(&exe,10),"must wait for real process exit");
        assert!(close_installed(&exe,3000));
        assert!(child.try_wait().unwrap().unwrap().success());
        assert!(close_installed(&exe,100));
    }
}
