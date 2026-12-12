#if NW_RUST_CORE
import Foundation
import NightwellCore

enum RustNetworkRequest {
    // Foundation resolves the URL and serializes Codable bodies. Rust owns the
    // mutable request's headers, timeout, cache policy and authentication fields.
    static func make(url: URL, method: String, body: Data?, device: String,
                     token: String, csrf: String, timeout: TimeInterval?) throws -> URLRequest {
        let nsURL = url as NSURL
        let nsBody = body.map { $0 as NSData }
        let deviceID = device as NSString
        let deviceToken = token as NSString
        let csrfToken = csrf as NSString
        let pointer = withExtendedLifetime((nsURL, nsBody, deviceID, deviceToken, csrfToken)) {
            method.withCString { m in
                url.path.withCString { path in
                    nw_api_make_request(Unmanaged.passUnretained(nsURL).toOpaque(),
                        m, path, url.query != nil,
                        Unmanaged.passUnretained(deviceID).toOpaque(),
                        Unmanaged.passUnretained(deviceToken).toOpaque(),
                        Unmanaged.passUnretained(csrfToken).toOpaque(),
                        nsBody.map { Unmanaged.passUnretained($0).toOpaque() },
                        timeout ?? 0, timeout != nil)
                }
            }
        }
        guard let pointer else { throw URLError(.badURL) }
        return Unmanaged<NSMutableURLRequest>.fromOpaque(pointer).takeRetainedValue() as URLRequest
    }
}
#endif
