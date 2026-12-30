import Foundation

/// MB12 : appareil partagé entre agents. Le serveur raccourcit la session courante.
public extension ApiClient {
    func passerEnPostePartage() async throws {
        _ = try await envoyer("POST", "/auth/poste-partage", corps: nil)
    }
}
