import Foundation

// « Messages de l'établissement » (socle 8, lot N9), miroir de `Diffusions.kt` : chacun, quel que soit son rôle, lit les messages
// diffusés par la direction, la vie scolaire ou un responsable, et les marque lus (la relance des non-lecteurs s'appuie dessus).
// Composer, valider à quatre yeux, annuler, suivre et relancer restent sur le web. Tant qu'aucun fournisseur n'est branché, la remise
// est simulée : le message se lit ici, sans push ni SMS.

/// `GET /notifications/diffusions/recues` : un message que **j'ai reçu**.
public struct DiffusionRecue: Decodable, Equatable, Identifiable, Sendable {
    public let diffusionId: String
    public let titre: String
    public let texte: String
    public let recueLe: String?
    public let luLe: String?
    public var id: String { diffusionId }

    public init(diffusionId: String, titre: String, texte: String, recueLe: String?, luLe: String?) {
        self.diffusionId = diffusionId
        self.titre = titre
        self.texte = texte
        self.recueLe = recueLe
        self.luLe = luLe
    }
}

public extension ApiClient {
    func diffusionsRecues() async throws -> [DiffusionRecue] { try await get("/notifications/diffusions/recues") }

    /// Marquer lu : geste explicite (ouverture du message), rejouable sans effet. 404 : message qui n'est pas à moi.
    func lireDiffusion(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/notifications/diffusions/\(seg(id))/lire", corps: Data("{}".utf8), cle: cle)
    }
}

/// Logique d'écran pure (testée hors iOS).
public enum Diffusions {
    /// Non lus d'abord, puis le plus récent.
    public static func trier(_ l: [DiffusionRecue]) -> [DiffusionRecue] {
        l.sorted { a, b in
            let aa = a.luLe == nil
            let bb = b.luLe == nil
            if aa != bb { return aa }
            return (a.recueLe ?? "") > (b.recueLe ?? "")
        }
    }

    public static func nonLus(_ l: [DiffusionRecue]) -> Int { l.filter { $0.luLe == nil }.count }

    public static func titreSection(_ l: [DiffusionRecue]) -> String {
        switch nonLus(l) {
        case 0: return "Messages de l'établissement"
        case 1: return "Messages de l'établissement (1 non lu)"
        case let n: return "Messages de l'établissement (\(n) non lus)"
        }
    }

    public static func intentionLire(_ id: String) -> String { "diffusion-lire-\(id)" }
}
