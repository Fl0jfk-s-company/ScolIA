import Foundation

// Gestes sur une conversation (socle 16) : signaler, couper les avis, corriger, retirer, signer un mot.
// Mêmes routes que le web (`ent-web-api/src/messagerie_actions.rs`). Le serveur décide des droits et des délais.

public struct CarteAction: Codable, Sendable {
    public let messageId: String
    public let nature: String
    enum CodingKeys: String, CodingKey { case messageId = "message_id", nature }

    /// Libellé d'un raccourci joint à un message (`nil` si le code est inconnu de cette version).
    public var libelle: String? {
        switch nature {
        case "justifier_absence": return "Justifier une absence"
        case "formulaire": return "Répondre à un formulaire"
        case "signature": return "Signer un document"
        case "rendez_vous": return "Prendre rendez-vous"
        case "facture": return "Voir la facture"
        default: return nil
        }
    }
}

public struct AbsentDuFil: Codable, Sendable {
    public let nom: String
    public let jusquAu: String
    enum CodingKeys: String, CodingKey { case nom, jusquAu = "jusqu_au" }

    /// Réponse d'absence d'un personnel : jamais le motif.
    public var phrase: String {
        let p = jusquAu.split(separator: "-")
        let date = p.count == 3 ? "\(p[2])/\(p[1])/\(p[0])" : jusquAu
        return "\(nom) est absent(e) jusqu'au \(date) : la réponse peut tarder. En cas d'urgence, écrivez à la vie scolaire."
    }
}

public struct ContexteFil: Codable, Sendable {
    public let cartes: [CarteAction]
    public let absents: [AbsentDuFil]
}

public struct SignalementPose: Codable, Sendable {
    public let filGele: Bool
    public let rappel: String?

    public init(filGele: Bool, rappel: String?) {
        self.filGele = filGele
        self.rappel = rappel
    }
}

public struct MotCarnet: Codable, Identifiable, Equatable, Sendable {
    public let messageId: String
    public let filId: String
    public let eleveId: String
    public let typeMot: String
    public let corps: String
    public let creeLe: String
    public let signatureRequise: Bool
    public let signatureComplete: Bool
    public let signeParMoi: Bool

    public var id: String { messageId }

    public init(messageId: String, filId: String, eleveId: String, typeMot: String, corps: String, creeLe: String,
                signatureRequise: Bool, signatureComplete: Bool, signeParMoi: Bool) {
        self.messageId = messageId
        self.filId = filId
        self.eleveId = eleveId
        self.typeMot = typeMot
        self.corps = corps
        self.creeLe = creeLe
        self.signatureRequise = signatureRequise
        self.signatureComplete = signatureComplete
        self.signeParMoi = signeParMoi
    }
}

public enum MessagerieGestes {
    /// Texte que le serveur met à la place d'un message retiré : plus aucun geste dessus.
    public static let messageRetire = "Message retiré par son auteur."
    public static let filFerme = "Cette conversation est fermée aux réponses pour le moment."
    public static let danger = "La direction est prévenue. En cas de danger immédiat, appelez le 17 ou le 112."

    public static let motifs: [(code: String, libelle: String)] = [
        ("harcelement", "Harcèlement"),
        ("maltraitance", "Maltraitance ou danger pour un enfant"),
        ("menace", "Menace"),
        ("injure", "Injure"),
        ("autre", "Autre"),
    ]

    public static func annonceSignalement(_ p: SignalementPose) -> String {
        var texte = "Signalement enregistré, la direction est prévenue."
        if p.filGele { texte += " La conversation est conservée en l'état." }
        if let r = p.rappel { texte += " Vous pouvez aussi appeler le \(r)." }
        return texte
    }

    public static func peutGerer(auteurUserId: String?, corps: String, moi: String) -> Bool {
        auteurUserId == moi && corps != messageRetire
    }

    public static func libelleType(_ code: String) -> String {
        switch code {
        case "information": return "Information"
        case "observation": return "Observation"
        case "oubli": return "Oubli"
        case "retard": return "Retard"
        case "demande_rdv": return "Demande de rendez-vous"
        case "autorisation": return "Autorisation"
        default: return "Mot"
        }
    }

    /// Les mots qui attendent la signature de cette personne, les plus anciens d'abord.
    public static func aSigner(_ mots: [MotCarnet]) -> [MotCarnet] {
        mots.filter { $0.signatureRequise && !$0.signatureComplete && !$0.signeParMoi }.sorted { $0.creeLe < $1.creeLe }
    }
}

private struct ReponseIgnoree: Decodable {}

public extension ApiClient {
    func contexteConversation(_ filId: String) async throws -> ContexteFil {
        try await get("/messagerie/fils/\(seg(filId))/contexte")
    }

    func signalerConversation(_ filId: String, motif: String, cle: String? = nil) async throws -> SignalementPose {
        try await post("/messagerie/fils/\(seg(filId))/signalements", ["motif": motif], cle: cle)
    }

    /// Signale un message précis d'une conversation (le serveur gèle le fil si le motif l'exige).
    func signalerMessage(_ filId: String, messageId: String, motif: String, cle: String? = nil) async throws -> SignalementPose {
        try await post("/messagerie/fils/\(seg(filId))/signalements", ["message_id": messageId, "motif": motif], cle: cle)
    }

    func muetConversation(_ filId: String, muet: Bool, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/messages/fils/\(seg(filId))/muet",
                              corps: try JSONSerialization.data(withJSONObject: ["muet": muet]), cle: cle)
    }

    func corrigerMessage(_ messageId: String, corps: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/messagerie/messages/\(seg(messageId))/corriger",
                              corps: try JSONSerialization.data(withJSONObject: ["corps": corps]), cle: cle)
    }

    func retirerMessage(_ messageId: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/messagerie/messages/\(seg(messageId))/retirer", corps: Data("{}".utf8), cle: cle)
    }

    func carnetEleve(_ eleveId: String) async throws -> [MotCarnet] {
        try await get("/eleves/\(seg(eleveId))/carnet-messagerie")
    }

    func signerMot(_ messageId: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/messages/mots/\(seg(messageId))/signer", corps: Data("{}".utf8), cle: cle)
    }
}
