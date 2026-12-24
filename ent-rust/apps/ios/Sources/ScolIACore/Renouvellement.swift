import Foundation

// Renouvellement de rentrée des accords (socle 18, lot FO8), miroir de `Renouvellement.kt`. Sources :
// `ent-db/src/accords_fo8.rs`, `ent-api/src/accords_s18.rs` (`GET /accords/renouvellement`,
// `POST /accords/renouvellement/reprendre`). La famille relit le texte en vigueur puis reprend, en un geste explicite, ce
// qu'elle avait **accordé** l'an dernier. Un usage nouveau ou un refus n'est jamais repris : le serveur le refuse. La
// campagne, le suivi et la revue du catalogue restent sur le web (D-003).

public struct UsageRenouvellement: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { code }
    public let code: String
    public let libelle: String
    /// `a_reprendre` (accordé l'an dernier), `nouveau`, `refuse` ou `valide`.
    public let statut: String
    public init(code: String, libelle: String, statut: String = "") { self.code = code; self.libelle = libelle; self.statut = statut }
    enum CodingKeys: String, CodingKey { case code, libelle, statut }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        code = try c.decode(String.self, forKey: .code)
        libelle = try c.decode(String.self, forKey: .libelle)
        statut = try c.decodeIfPresent(String.self, forKey: .statut) ?? ""
    }
}

public struct AccordRenouvellement: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { objetCode }
    public let objetCode: String
    public let libelle: String
    public let versionCourante: Int
    public let versionPrecedente: Int?
    public let textePrecedent: String?
    public let texte: String
    public let texteProvisoire: Bool
    public let usages: [UsageRenouvellement]
    public init(objetCode: String, libelle: String, versionCourante: Int = 1, versionPrecedente: Int? = nil, textePrecedent: String? = nil, texte: String = "", texteProvisoire: Bool = false, usages: [UsageRenouvellement] = []) {
        self.objetCode = objetCode; self.libelle = libelle; self.versionCourante = versionCourante; self.versionPrecedente = versionPrecedente
        self.textePrecedent = textePrecedent; self.texte = texte; self.texteProvisoire = texteProvisoire; self.usages = usages
    }
    enum CodingKeys: String, CodingKey { case objetCode, libelle, versionCourante, versionPrecedente, textePrecedent, texte, texteProvisoire, usages }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        objetCode = try c.decode(String.self, forKey: .objetCode)
        libelle = try c.decode(String.self, forKey: .libelle)
        versionCourante = try c.decodeIfPresent(Int.self, forKey: .versionCourante) ?? 1
        versionPrecedente = try c.decodeIfPresent(Int.self, forKey: .versionPrecedente)
        textePrecedent = try c.decodeIfPresent(String.self, forKey: .textePrecedent)
        texte = try c.decodeIfPresent(String.self, forKey: .texte) ?? ""
        texteProvisoire = try c.decodeIfPresent(Bool.self, forKey: .texteProvisoire) ?? false
        usages = try c.decodeIfPresent([UsageRenouvellement].self, forKey: .usages) ?? []
    }
}

public struct SujetRenouvellement: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { eleveId ?? "moi" }
    public let eleveId: String?
    public let prenom: String
    public let accords: [AccordRenouvellement]
    public init(eleveId: String? = nil, prenom: String = "", accords: [AccordRenouvellement] = []) {
        self.eleveId = eleveId; self.prenom = prenom; self.accords = accords
    }
    enum CodingKeys: String, CodingKey { case eleveId, prenom, accords }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        eleveId = try c.decodeIfPresent(String.self, forKey: .eleveId)
        prenom = try c.decodeIfPresent(String.self, forKey: .prenom) ?? ""
        accords = try c.decodeIfPresent([AccordRenouvellement].self, forKey: .accords) ?? []
    }
}

public struct CampagneVue: Decodable, Equatable, Sendable {
    public let message: String?
    public init(message: String? = nil) { self.message = message }
    enum CodingKeys: String, CodingKey { case message }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        message = try c.decodeIfPresent(String.self, forKey: .message)
    }
}

/// `GET /accords/renouvellement`.
public struct PlanRenouvellement: Decodable, Equatable, Sendable {
    public let campagne: CampagneVue?
    public let sujets: [SujetRenouvellement]
    public init(campagne: CampagneVue? = nil, sujets: [SujetRenouvellement] = []) { self.campagne = campagne; self.sujets = sujets }
    enum CodingKeys: String, CodingKey { case campagne, sujets }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        campagne = try c.decodeIfPresent(CampagneVue.self, forKey: .campagne)
        sujets = try c.decodeIfPresent([SujetRenouvellement].self, forKey: .sujets) ?? []
    }
}

/// Corps de `POST /accords/renouvellement/reprendre` : `versionVue` est le numéro du texte que la famille vient de lire.
public struct ReprendreBody: Encodable, Equatable, Sendable {
    public let objetCode: String
    public let eleveId: String?
    public let versionVue: Int
    public let usages: [String]
}

/// Logique d'écran pure (testée hors iOS). Le serveur reste la référence pour toute règle.
public enum Renouvellement {
    public static let confirmation = "J'ai lu le texte en vigueur et je reprends mes choix de l'an dernier."
    public static let resultat = "Vos choix de l'an dernier sont repris."

    /// Usages que la reprise renouvelle : ceux accordés l'an dernier, jamais un usage nouveau ni un refus.
    public static func usagesAReprendre(_ a: AccordRenouvellement) -> [String] {
        a.usages.filter { $0.statut == "a_reprendre" }.map { $0.code }
    }

    public static func corps(_ a: AccordRenouvellement, eleveId: String?) -> ReprendreBody {
        ReprendreBody(objetCode: a.objetCode, eleveId: eleveId, versionVue: a.versionCourante, usages: usagesAReprendre(a))
    }

    /// Nombre d'accords à reprendre (pastille).
    public static func aRenouveler(_ p: PlanRenouvellement) -> Int { p.sujets.reduce(0) { $0 + $1.accords.count } }

    public static func libelleStatut(_ statut: String) -> String {
        switch statut {
        case "a_reprendre": return "Accordé l'an dernier"
        case "nouveau": return "Nouveau : à décider"
        case "refuse": return "Refus maintenu"
        case "valide": return "Encore valable"
        default: return "À vérifier"
        }
    }

    public static func intention(_ c: ReprendreBody) -> String {
        "renouvellement:\(c.objetCode):\(c.eleveId ?? ""):\(c.versionVue):" + c.usages.joined(separator: ",")
    }
}

public extension ApiClient {
    func planRenouvellement() async throws -> PlanRenouvellement { try await get("/accords/renouvellement") }

    /// `cle` : même clé pour la même reprise tant que l'issue est incertaine (voir `ClesIntention`).
    func reprendreChoix(_ corps: ReprendreBody, cle: String? = nil) async throws -> MaDecision {
        try decoder(try await envoyer("POST", "/accords/renouvellement/reprendre", corps: try Self.encodeur.encode(corps), cle: cle))
    }
}
