import Foundation

// Assistant, message préparé et carte de confirmation (socle 30, CH7a serveur, CH9 appli), miroir de `AssistantBrouillon.kt`.
// L'assistant **rédige**, la personne **relit et confirme** : rien n'est envoyé avant la confirmation. L'aperçu est écrit par le
// serveur. La confirmation d'un message (niveau N3, irréversible) demande le déverrouillage de l'appareil (Face ID, Touch ID ou
// code) puis le serveur exige une session ouverte par passkey ; elle ne porte aucun paramètre (R-CH18). Si le texte a changé
// depuis l'aperçu, le serveur refuse et renvoie un nouvel aperçu à relire. Jamais en cache.

/// Corps de `POST /ia/messages/preparer` pour un premier message à propos d'un élève (aucune donnée d'élève n'est jointe).
public struct PreparerMessageEleveBody: Encodable, Equatable, Sendable {
    public let consigne: String
    public let eleveId: String
}

public struct MessagePrepare: Decodable, Equatable, Sendable {
    public let brouillonId: String
    public let apercu: String
    public let mention: String
    enum CodingKeys: String, CodingKey { case brouillonId, apercu, mention }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        brouillonId = try c.decode(String.self, forKey: .brouillonId)
        apercu = try c.decodeIfPresent(String.self, forKey: .apercu) ?? ""
        mention = try c.decodeIfPresent(String.self, forKey: .mention) ?? Assistant.mentionParDefaut
    }
}

public struct BrouillonIa: Decodable, Equatable, Sendable {
    public let id: String
    public let commandeCode: String
    public let niveau: String
    public let etat: String
    public let apercu: String
    public let mention: String
    public init(id: String, commandeCode: String, niveau: String, etat: String, apercu: String, mention: String = Assistant.mentionParDefaut) {
        self.id = id; self.commandeCode = commandeCode; self.niveau = niveau; self.etat = etat; self.apercu = apercu; self.mention = mention
    }
    enum CodingKeys: String, CodingKey { case id, commandeCode, niveau, etat, apercu, mention }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        commandeCode = try c.decode(String.self, forKey: .commandeCode)
        niveau = try c.decode(String.self, forKey: .niveau)
        etat = try c.decode(String.self, forKey: .etat)
        apercu = try c.decode(String.self, forKey: .apercu)
        mention = try c.decodeIfPresent(String.self, forKey: .mention) ?? Assistant.mentionParDefaut
    }
}

/// `issue` : `execute` ou `refuse_reverification` (avec le nouvel aperçu à relire).
public struct IssueConfirmation: Decodable, Equatable, Sendable {
    public let issue: String
    public let nouvelApercu: String?
}

public enum AssistantMessage {
    public static let maxConsigne = 4000
    public static let niveauRenforce = "N3"

    public static let mentionConfirmation = "Rien n'est envoyé avant votre confirmation. Un message envoyé ne se reprend pas."
    public static let envoye = "Le message est envoyé."
    public static let abandonne = "Le brouillon est abandonné : rien n'a été envoyé."
    public static let relire = "Le texte a changé depuis l'aperçu : relisez le nouvel aperçu avant de confirmer."
    public static let deverrouillageRefuse = "Le déverrouillage de l'appareil est nécessaire pour envoyer ce message. Rien n'a été envoyé."
    public static let aideConsigne = "L'assistant ne voit aucune donnée de l'ENT : seul ce que vous écrivez ici lui est transmis. N'y mettez ni nom d'élève, ni donnée de santé ; vous les ajouterez en relisant."

    public static func erreurConsigne(_ consigne: String) -> String? {
        let c = Assistant.net(consigne)
        if c.isEmpty { return "Dites à l'assistant ce que le message doit contenir." }
        if c.unicodeScalars.count > maxConsigne { return "Consigne de \(maxConsigne) caractères au plus." }
        return nil
    }

    public static func corps(eleveId: String, consigne: String) -> PreparerMessageEleveBody {
        PreparerMessageEleveBody(consigne: Assistant.net(consigne), eleveId: eleveId)
    }

    /// Le niveau renforcé demande le déverrouillage de l'appareil avant d'appeler le serveur.
    public static func exigeDeverrouillage(_ b: BrouillonIa) -> Bool { b.niveau == niveauRenforce }

    /// Seul un brouillon proposé peut être confirmé ; les autres états sont définitifs.
    public static func peutConfirmer(_ b: BrouillonIa) -> Bool { b.etat == "propose" }

    public static func libelleEtat(_ etat: String) -> String {
        switch etat {
        case "propose": return "À relire et confirmer"
        case "execute": return "Envoyé"
        case "abandonne": return "Abandonné"
        case "expire": return "Expiré : demandez un nouveau texte"
        case "refuse_reverification": return "À relire : le texte a changé"
        case "echec": return "Non envoyé"
        default: return "En cours"
        }
    }

    public static func libelleIssue(_ i: IssueConfirmation) -> String { i.issue == "execute" ? envoye : relire }
}

public extension ApiClient {
    func preparerMessage(_ corps: PreparerMessageEleveBody) async throws -> MessagePrepare {
        try decoder(try await envoyer("POST", "/ia/messages/preparer", corps: try Self.encodeur.encode(corps), cle: nil))
    }

    func brouillonIa(_ id: String) async throws -> BrouillonIa { try await get("/ia/brouillons/\(seg(id))") }

    /// Corps vide : aucun paramètre ne se confirme (R-CH18).
    func confirmerBrouillon(_ id: String) async throws -> IssueConfirmation {
        try decoder(try await envoyer("POST", "/ia/brouillons/\(seg(id))/confirmer", corps: nil, cle: nil))
    }

    /// Réponse 204 sans corps.
    func abandonnerBrouillon(_ id: String) async throws {
        _ = try await envoyer("POST", "/ia/brouillons/\(seg(id))/abandonner", corps: nil, cle: nil)
    }
}
