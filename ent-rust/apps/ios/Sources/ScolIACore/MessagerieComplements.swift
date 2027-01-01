import Foundation

// MARK: - Compléments de la messagerie (socle 16) : charte, mot de la famille, écriture discrète, flux, documents
// Mêmes routes que le web (`ent-web-api/src/messagerie_complements.rs`). Le serveur décide des droits.

public struct CharteMessagerie: Codable, Sendable {
    public let version: Int
    public let texte: String
    public let acceptee: Bool

    public init(version: Int, texte: String, acceptee: Bool) {
        self.version = version
        self.texte = texte
        self.acceptee = acceptee
    }
}

public struct BoiteDiscrete: Codable, Identifiable, Sendable {
    public let boiteId: String
    public let libelle: String
    public let messageAccueil: String?
    public let bandeauUrgence: String?

    public var id: String { boiteId }
}

public struct FluxFil: Codable, Sendable {
    public let filId: String

    public init(filId: String) { self.filId = filId }
}

public struct FluxMessages: Codable, Sendable {
    public let curseur: String
    public let resynchro: Bool
    public let fils: [FluxFil]

    public init(curseur: String, resynchro: Bool = false, fils: [FluxFil] = []) {
        self.curseur = curseur
        self.resynchro = resynchro
        self.fils = fils
    }
}

public struct CarteDocument: Codable, Identifiable, Sendable {
    public let id: String
    public let messageId: String
    public let lisible: Bool
    public let titre: String?
}

public enum MessagerieComplements {
    /// Attente demandée au serveur : sous le délai de lecture du transport.
    public static let attenteFlux = 10
    /// Pauses entre deux relevés, et après un échec (secondes).
    public static let pauseFlux: UInt64 = 2
    public static let pauseEchec: UInt64 = 20

    public static let objetsMot: [(code: String, libelle: String)] = [
        ("retard", "Retard"), ("absence", "Absence"), ("demande", "Demande"), ("information", "Information"),
    ]

    /// Faut-il relire l'écran ? `filOuvert` nul : la liste.
    public static func aRelire(_ flux: FluxMessages, filOuvert: String?) -> Bool {
        if flux.resynchro { return true }
        guard let f = filOuvert else { return !flux.fils.isEmpty }
        return flux.fils.contains { $0.filId.lowercased() == f.lowercased() }
    }

    /// Type d'un document d'après ses premiers octets (la carte ne le donne pas).
    public static func typeDocument(_ d: Data) -> String {
        let o = [UInt8](d.prefix(4))
        if o.starts(with: [0x25, 0x50, 0x44, 0x46]) { return "application/pdf" }
        if o.starts(with: [0x89, 0x50, 0x4E, 0x47]) { return "image/png" }
        if o.starts(with: [0xFF, 0xD8, 0xFF]) { return "image/jpeg" }
        return "application/octet-stream"
    }
}

/// Envoi limité par la direction : message neutre et demande de réexamen (MSG-335).
public struct MaRestriction: Codable, Sendable {
    public let information: String
    public let demandeEnAttente: Bool
    public let peutDemander: Bool
    public let derniereReponse: String?
}

public extension ApiClient {
    func maRestriction() async throws -> MaRestriction? { try await get("/messagerie/protection/ma-restriction") }

    func demanderReexamen(_ message: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/messagerie/protection/ma-restriction/reexamen",
                              corps: try JSONSerialization.data(withJSONObject: ["message": message]), cle: cle)
    }

    func charteMessagerie() async throws -> CharteMessagerie { try await get("/messagerie/charte") }

    func accepterCharteMessagerie(_ version: Int, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/messagerie/charte/accepter",
                              corps: try JSONSerialization.data(withJSONObject: ["version": version]), cle: cle)
    }

    /// Mot de la famille à l'établissement (MSG-121).
    func ecrireMotFamille(eleveId: String, objet: String, corps: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/messages/mots/famille",
                              corps: try JSONSerialization.data(withJSONObject: ["eleve_id": eleveId, "objet": objet, "corps": corps]), cle: cle)
    }

    func boitesDiscretes() async throws -> [BoiteDiscrete] { try await get("/messagerie/discret/boites") }

    /// Écriture discrète d'un élève (MSG-128) : ses responsables ne la voient pas.
    func ecrireDiscretement(boiteId: String, message: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/messagerie/discret",
                              corps: try JSONSerialization.data(withJSONObject: ["boite_id": boiteId, "message": message]), cle: cle)
    }

    func fluxMessages(_ curseur: String?) async throws -> FluxMessages {
        let apres = curseur.map { "&apres=\(seg($0))" } ?? ""
        return try await get("/messages/flux?attente=\(MessagerieComplements.attenteFlux)\(apres)")
    }

    func cartesDocument(_ filId: String) async throws -> [CarteDocument] {
        try await get("/messages/fils/\(seg(filId))/cartes")
    }

    func octetsCarteDocument(_ carteId: String) async throws -> Data {
        try await getBrut("/messages/cartes/\(seg(carteId))/document")
    }
}
