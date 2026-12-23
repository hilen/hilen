#import <UIKit/UIKit.h>
#include "entry.h"

@interface HilenApp : UIResponder <UIApplicationDelegate>
@end

@implementation HilenApp
@end

@interface HilenScene : UIResponder <UIWindowSceneDelegate>
@property(nonatomic, strong) UIWindow *window;
@end

@implementation HilenScene
- (void)scene:(UIScene *)scene willConnectToSession:(UISceneSession *)session options:(UISceneConnectionOptions *)options {
    if (![scene isKindOfClass:UIWindowScene.class]) return;
    static UITextView *output;
    BOOL start = output == nil;
    if (start) {
        output = [UITextView new];
        output.editable = NO;
        output.backgroundColor = UIColor.systemBackgroundColor;
        output.textColor = UIColor.labelColor;
        output.font = [UIFontMetrics.defaultMetrics scaledFontForFont:[UIFont monospacedSystemFontOfSize:15 weight:UIFontWeightRegular]];
        output.adjustsFontForContentSizeCategory = YES;
        output.textContainerInset = UIEdgeInsetsMake(16, 16, 16, 16);
        output.text = @"Running...";
    }
    UIViewController *screen = [UIViewController new];
    screen.title = NSBundle.mainBundle.infoDictionary[@"CFBundleName"];
    screen.view = output;
    self.window = [[UIWindow alloc] initWithWindowScene:(UIWindowScene *)scene];
    self.window.rootViewController = [[UINavigationController alloc] initWithRootViewController:screen];
    [self.window makeKeyAndVisible];
    if (!start) return;
    NSString *folder = NSSearchPathForDirectoriesInDomains(NSDocumentDirectory, NSUserDomainMask, YES).firstObject;
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
        int code = hilen_mobile_run(folder.fileSystemRepresentation, 0, getenv("HILEN_LISTS") != NULL);
        NSMutableString *text = [NSMutableString string];
        for (NSString *name in @[@"output.txt", @"errors.txt"]) {
            NSString *file = [folder stringByAppendingPathComponent:name];
            NSString *content = [NSString stringWithContentsOfFile:file encoding:NSUTF8StringEncoding error:nil];
            if (content) [text appendString:content];
        }
        [text appendFormat:@"\nExit code %d", code];
        dispatch_async(dispatch_get_main_queue(), ^{ output.text = text; });
    });
}

- (void)sceneDidDisconnect:(UIScene *)scene {
    self.window = nil;
}
@end

int main(int argc, char **argv) {
    @autoreleasepool {
        return UIApplicationMain(argc, argv, nil, NSStringFromClass(HilenApp.class));
    }
}
