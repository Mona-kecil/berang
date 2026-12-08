// Asks the real Sparkle, which the Mac's Berang runs, how it reads a feed: which items are for the Mac, and which it
// skips. It passes only if the feed's Mac zip is the one Mac item and the Windows installer is not a Mac item.
//
//   clang -fobjc-arc -F <folder of Sparkle.framework> -I <Sparkle.framework>/Versions/B/PrivateHeaders \
//     -framework Foundation -framework Sparkle -Wl,-rpath,<folder of Sparkle.framework> -o sparkle-check sparkle-check.m
//   ./sparkle-check appcast.xml Berang.zip Berang-Setup.exe
//
// Sparkle doesn't offer a public way to read a feed outside an updater, so this calls the initializer its own updater
// uses. It is written for the Sparkle version that the release workflow downloads (model/Update.tla, SkipOtherOs).

#import <Foundation/Foundation.h>
#import <Sparkle/Sparkle.h>
#import <Sparkle/SPUAppcastItemStateResolver.h>

@interface SUAppcast (Private)
- (instancetype)initWithXMLData:(NSData *)data
                  relativeToURL:(NSURL *)url
                  stateResolver:(SPUAppcastItemStateResolver *)resolver
        signingValidationStatus:(NSInteger)status
                          error:(NSError **)error;
@end

int main(int argc, char **argv) {
  @autoreleasepool {
    if (argc != 4) {
      fprintf(stderr, "usage: sparkle-check FEED MAC_FILE OTHER_FILE\n");
      return 2;
    }
    NSData *data = [NSData dataWithContentsOfFile:@(argv[1])];
    if (!data) {
      fprintf(stderr, "can't read %s\n", argv[1]);
      return 2;
    }
    NSString *macFile = @(argv[2]);
    NSString *otherFile = @(argv[3]);
    SUStandardVersionComparator *comparator = [SUStandardVersionComparator defaultComparator];
    SPUAppcastItemStateResolver *resolver =
        [[SPUAppcastItemStateResolver alloc] initWithHostVersion:@"0"
                                    applicationVersionComparator:comparator
                                       standardVersionComparator:comparator];
    NSError *error = nil;
    SUAppcast *appcast = [[SUAppcast alloc] initWithXMLData:data
                                              relativeToURL:nil
                                              stateResolver:resolver
                                    signingValidationStatus:0
                                                      error:&error];
    if (!appcast) {
      fprintf(stderr, "Sparkle can't read the feed: %s\n", error.description.UTF8String);
      return 1;
    }
    BOOL macTaken = NO, otherTaken = NO;
    int macItems = 0;
    for (SUAppcastItem *item in appcast.items) {
      NSString *url = item.fileURL.absoluteString;
      printf("Sparkle reads %s (sparkle:os=%s) as %s\n", url.UTF8String,
             item.osString.UTF8String ?: "none", item.macOsUpdate ? "a Mac update" : "not a Mac update");
      if (item.macOsUpdate) macItems++;
      if ([url hasSuffix:macFile] && item.macOsUpdate) macTaken = YES;
      if ([url hasSuffix:otherFile] && item.macOsUpdate) otherTaken = YES;
    }
    if (!macTaken || otherTaken || macItems != 1) {
      fprintf(stderr, "FAILED: Sparkle must take %s and only that one, and skip %s\n", argv[2], argv[3]);
      return 1;
    }
    printf("ok: Sparkle takes %s and skips %s\n", argv[2], argv[3]);
  }
  return 0;
}
