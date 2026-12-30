// Included by Bridge.m. All UI and preference changes run on the main queue.
static NSString *installedVersion(void) {
    return [NSBundle.mainBundle objectForInfoDictionaryKey:@"CFBundleShortVersionString"] ?: @"0.10.6";
}
static NSString *newestMacRelease(id releases, NSString *current) {
    if (![releases isKindOfClass:NSArray.class]) return nil;
    NSString *best=current;
    for (id r in releases) {
        if (![r isKindOfClass:NSDictionary.class] || ![r[@"tag_name"] isKindOfClass:NSString.class] ||
            ![r[@"assets"] isKindOfClass:NSArray.class]) return nil;
        if (![r[@"draft"] isEqual:@NO] ||
            ![r[@"prerelease"] isEqual:@NO] || ![r[@"assets"] isKindOfClass:NSArray.class]) continue;
        NSString *tag=r[@"tag_name"];
        if (![tag isKindOfClass:NSString.class] || tag.length>32 ||
            [tag rangeOfString:@"^v[0-9]+[.][0-9]+[.][0-9]+$" options:NSRegularExpressionSearch].length!=tag.length ||
            tag.length<6) continue;
        NSString *v=[tag substringFromIndex:1];
        if ([v compare:best options:NSNumericSearch]!=NSOrderedDescending) continue;
        NSString *file=[NSString stringWithFormat:@"SnapInk-%@-macOS-arm64.dmg",tag];
        for (id a in r[@"assets"]) {
            if ([a isKindOfClass:NSDictionary.class] && [a[@"name"] isEqual:file] && [a[@"state"] isEqual:@"uploaded"]) best=v;
        }
    }
    return best;
}
static NSTimer *updateTimer;
static BOOL checking, manualPending;
static BOOL alertsOn(void) { return [NSUserDefaults.standardUserDefaults boolForKey:@"UpdateAlerts"]; }
static void checkUpdates(BOOL manual) {
    manualPending |= manual;
    if (checking) return;
    checking=YES;
    NSURL *url=[NSURL URLWithString:@"https://api.github.com/repos/Sentinel95/SnapInk/releases?per_page=100"];
    NSMutableURLRequest *request=[NSMutableURLRequest requestWithURL:url cachePolicy:NSURLRequestReloadIgnoringLocalCacheData timeoutInterval:15];
    [request setValue:@"SnapInk-macOS" forHTTPHeaderField:@"User-Agent"];
    NSURLSession *session=[NSURLSession sessionWithConfiguration:NSURLSessionConfiguration.ephemeralSessionConfiguration];
    [[session dataTaskWithRequest:request completionHandler:^(NSData *data,NSURLResponse *response,NSError *error){
        id feed=(!error && [(NSHTTPURLResponse *)response statusCode]==200 && data.length && data.length<=8388608)
            ? [NSJSONSerialization JSONObjectWithData:data options:0 error:NULL] : nil;
        NSString *best=newestMacRelease(feed,installedVersion());
        dispatch_async(dispatch_get_main_queue(), ^{
            BOOL requested=manualPending;
            manualPending=checking=NO;
            BOOL newer=best && ![best isEqual:installedVersion()];
            NSUserDefaults *defaults=NSUserDefaults.standardUserDefaults;
            if (!requested && (!alertsOn() || !newer || [[defaults stringForKey:@"LastMacAlert"] isEqual:best])) return;
            NSString *message=!best ? @"Could not check for updates. Try again later." :
                newer ? [NSString stringWithFormat:@"SnapInk v%@ is available.",best] :
                [NSString stringWithFormat:@"SnapInk v%@ is up to date.",installedVersion()];
            if (newer && alertsOn()) [defaults setObject:best forKey:@"LastMacAlert"];
            si_feedback(message.UTF8String);
            if (!requested) {
                // Background checks must never interrupt a drag or steal focus.
                statusItem.button.image=[NSImage imageWithSystemSymbolName:@"arrow.down.circle.fill" accessibilityDescription:message];
                return;
            }
            statusItem.button.image=[NSImage imageWithSystemSymbolName:@"viewfinder" accessibilityDescription:@"SnapInk"];
            NSAlert *alert=[NSAlert new];
            alert.messageText=message;
            if (newer) [alert addButtonWithTitle:@"View release"];
            [alert addButtonWithTitle:newer ? @"Later" : @"OK"];
            if ([alert runModal]==NSAlertFirstButtonReturn && newer) {
                NSString *page=[@"https://github.com/Sentinel95/SnapInk/releases/tag/v" stringByAppendingString:best];
                [NSWorkspace.sharedWorkspace openURL:[NSURL URLWithString:page]];
            }
        });
    }] resume];
    [session finishTasksAndInvalidate];
}
static void scheduleUpdates(void) {
    [updateTimer invalidate];
    updateTimer=nil;
    if (!alertsOn()) { statusItem.button.image=[NSImage imageWithSystemSymbolName:@"viewfinder" accessibilityDescription:@"SnapInk"]; return; }
    updateTimer=[NSTimer scheduledTimerWithTimeInterval:900 repeats:YES block:^(NSTimer *timer){checkUpdates(NO);}];
    checkUpdates(NO);
}
