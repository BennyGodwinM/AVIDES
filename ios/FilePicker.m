// Native Files-app pickers for the Rust UI (rfd has no iOS backend).
// Rust calls these on any thread; UIKit work is dispatched to the main thread.
#import <UIKit/UIKit.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>

typedef void (*avides_path_cb)(const char *path);

static UIViewController *avides_top_controller(void) {
    UIViewController *vc = nil;
    for (UIScene *scene in UIApplication.sharedApplication.connectedScenes) {
        if (![scene isKindOfClass:UIWindowScene.class]) continue;
        for (UIWindow *w in ((UIWindowScene *)scene).windows) {
            if (w.isKeyWindow) { vc = w.rootViewController; break; }
        }
        if (vc) break;
    }
    while (vc.presentedViewController) vc = vc.presentedViewController;
    return vc;
}

@interface AvidesPickerDelegate : NSObject <UIDocumentPickerDelegate>
@property(nonatomic, assign) avides_path_cb callback;
@property(nonatomic, strong) AvidesPickerDelegate *selfRef;
@end

@implementation AvidesPickerDelegate
- (void)documentPicker:(UIDocumentPickerViewController *)controller didPickDocumentsAtURLs:(NSArray<NSURL *> *)urls {
    NSURL *url = urls.firstObject;
    if (self.callback) self.callback(url ? url.path.fileSystemRepresentation : NULL);
    self.selfRef = nil;
}
- (void)documentPickerWasCancelled:(UIDocumentPickerViewController *)controller {
    if (self.callback) self.callback(NULL);
    self.selfRef = nil;
}
@end

static void avides_present(UIDocumentPickerViewController *picker, avides_path_cb cb) {
    AvidesPickerDelegate *d = [AvidesPickerDelegate new];
    d.callback = cb;
    d.selfRef = d; // the picker only holds its delegate weakly
    picker.delegate = d;
    UIViewController *top = avides_top_controller();
    if (top) {
        [top presentViewController:picker animated:YES completion:nil];
    } else {
        cb(NULL);
        d.selfRef = nil;
    }
}

// Choose a file to open. The chosen file is copied into the app's temporary folder and its
// path is passed to `cb` (NULL when cancelled).
void avides_pick_file(avides_path_cb cb) {
    dispatch_async(dispatch_get_main_queue(), ^{
        UIDocumentPickerViewController *p =
            [[UIDocumentPickerViewController alloc] initForOpeningContentTypes:@[ UTTypeItem ] asCopy:YES];
        p.allowsMultipleSelection = NO;
        avides_present(p, cb);
    });
}

// Offer the file at `path` for saving to Files ("Save to Files" sheet). `cb` gets the saved
// location, or NULL when cancelled.
void avides_export_file(const char *path, avides_path_cb cb) {
    NSString *s = [NSString stringWithUTF8String:path];
    dispatch_async(dispatch_get_main_queue(), ^{
        NSURL *url = [NSURL fileURLWithPath:s];
        UIDocumentPickerViewController *p =
            [[UIDocumentPickerViewController alloc] initForExportingURLs:@[ url ] asCopy:YES];
        avides_present(p, cb);
    });
}
