import Foundation

// Autorisations et consentements de la famille (socle 18, accords), miroir de `Autorisations.kt`. Sources :
// `ent-db/src/accords.rs`, `ent-api/src/accords_s18.rs` (`GET /accords/mes`, `POST /accords/decider`,
// `POST /accords/retirer`). Le décideur ne voit que **sa** décision (R-FC16) ; le serveur juge la qualité du décideur, la
// version du texte et chaque usage. La rédaction, les usages et les grilles de classe restent sur le web (D-003).

/// Un usage d'un accord. `maDecision` : `true` accordé, `false` refusé ou retiré, absent = jamais décidé.
public struct MonUsage: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { code }
    public let code: String
    public let libelle: String
    public let maDecision: Bool?
    public let decideLe: String?
    /// Décidé sur l'objet, pas sur cet usage (ajouté depuis) : à renouveler.
    public let aRenouveler: Bool
    public init(code: String, libelle: String, maDecision: Bool? = nil, decideLe: String? = nil, aRenouveler: Bool = false) {
        self.code = code; self.libelle = libelle; self.maDecision = maDecision; self.decideLe = decideLe; self.aRenouveler = aRenouveler
    }
    enum CodingKeys: String, CodingKey { case code, libelle, maDecision, decideLe, aRenouveler }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        code = try c.decode(String.self, forKey: .code)
        libelle = try c.decode(String.self, forKey: .libelle)
        maDecision = try c.decodeIfPresent(Bool.self, forKey: .maDecision)
        decideLe = try c.decodeIfPresent(String.self, forKey: .decideLe)
        aRenouveler = try c.decodeIfPresent(Bool.self, forKey: .aRenouveler) ?? false
    }
}

public struct MonAccord: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { objetCode }
    public let objetCode: String
    public let libelle: String
    public let nature: String
    public let versionCourante: Int
    public let texte: String
    public let texteProvisoire: Bool
    public let usages: [MonUsage]
    public let qualite: String
    public let preuveMin: String
    /// Traductions saisies par l'établissement ; `texte` (français) fait foi.
    public let traductions: [TraductionAccord]
    public let languePreferee: String?
    public init(objetCode: String, libelle: String, nature: String = "", versionCourante: Int = 1, texte: String = "", texteProvisoire: Bool = false, usages: [MonUsage] = [], qualite: String = "", preuveMin: String = "", traductions: [TraductionAccord] = [], languePreferee: String? = nil) {
        self.objetCode = objetCode; self.libelle = libelle; self.nature = nature; self.versionCourante = versionCourante
        self.texte = texte; self.texteProvisoire = texteProvisoire; self.usages = usages; self.qualite = qualite
        self.preuveMin = preuveMin; self.traductions = traductions; self.languePreferee = languePreferee
    }
    enum CodingKeys: String, CodingKey { case objetCode, libelle, nature, versionCourante, texte, texteProvisoire, usages, qualite, preuveMin, traductions, languePreferee }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        objetCode = try c.decode(String.self, forKey: .objetCode)
        libelle = try c.decode(String.self, forKey: .libelle)
        nature = try c.decodeIfPresent(String.self, forKey: .nature) ?? ""
        versionCourante = try c.decodeIfPresent(Int.self, forKey: .versionCourante) ?? 1
        texte = try c.decodeIfPresent(String.self, forKey: .texte) ?? ""
        texteProvisoire = try c.decodeIfPresent(Bool.self, forKey: .texteProvisoire) ?? false
        usages = try c.decodeIfPresent([MonUsage].self, forKey: .usages) ?? []
        qualite = try c.decodeIfPresent(String.self, forKey: .qualite) ?? ""
        preuveMin = try c.decodeIfPresent(String.self, forKey: .preuveMin) ?? ""
        traductions = try c.decodeIfPresent([TraductionAccord].self, forKey: .traductions) ?? []
        languePreferee = try c.decodeIfPresent(String.self, forKey: .languePreferee)
    }
}

public struct TraductionAccord: Decodable, Equatable, Sendable {
    public let langue: String
    public let texte: String
    public init(langue: String, texte: String) { self.langue = langue; self.texte = texte }
}

/// `POST /accords/signature/preparer` : le document préparé (sans identifiant quand un refus complet est enregistré).
public struct DemandeSignatureAccord: Decodable, Equatable, Sendable {
    public let demandeId: String?
    public let signee: Bool
    public let enregistree: Bool
}

public struct ConclusionSignatureBody: Encodable, Sendable { public let demandeId: String }

/// `GET /accords/mes` : les accords d'un sujet (un enfant, ou la personne elle-même quand `eleveId` est absent).
public struct MesAccordsSujet: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { eleveId ?? "moi" }
    public let eleveId: String?
    public let prenom: String
    public let accords: [MonAccord]
    public init(eleveId: String? = nil, prenom: String = "", accords: [MonAccord] = []) {
        self.eleveId = eleveId; self.prenom = prenom; self.accords = accords
    }
    enum CodingKeys: String, CodingKey { case eleveId, prenom, accords }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        eleveId = try c.decodeIfPresent(String.self, forKey: .eleveId)
        prenom = try c.decodeIfPresent(String.self, forKey: .prenom) ?? ""
        accords = try c.decodeIfPresent([MonAccord].self, forKey: .accords) ?? []
    }
}

public struct ChoixUsageBody: Encodable, Equatable, Sendable { public let code: String; public let accorde: Bool }

/// Corps de `POST /accords/decider`.
public struct DecisionBody: Encodable, Equatable, Sendable {
    public let objetCode: String
    public let eleveId: String?
    public let usages: [ChoixUsageBody]
}

/// Corps de `POST /accords/retirer` : sans `usages`, tout l'accord est retiré.
public struct RetraitBody: Encodable, Equatable, Sendable {
    public let objetCode: String
    public let eleveId: String?
}

/// Réponse de décision et de retrait : seulement **ma** décision (les usages `[code, bool]` ne sont pas lus).
public struct MaDecision: Decodable, Equatable, Sendable {
    public let decisionId: String
    public let decision: String
    public let qualite: String
    public let version: Int
    enum CodingKeys: String, CodingKey { case decisionId, decision, qualite, version }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        decisionId = try c.decodeIfPresent(String.self, forKey: .decisionId) ?? ""
        decision = try c.decodeIfPresent(String.self, forKey: .decision) ?? ""
        qualite = try c.decodeIfPresent(String.self, forKey: .qualite) ?? ""
        version = try c.decodeIfPresent(Int.self, forKey: .version) ?? 0
    }
}

/// Logique d'écran pure (testée hors iOS). Le serveur reste la référence pour toute règle.
public enum Autorisations {
    public static let messageCoupure = "La connexion a échoué : votre choix n'est peut-être pas enregistré. Renvoyez-le sans le modifier (il ne sera pas enregistré deux fois) ou rouvrez l'écran pour vérifier."

    public static let aSigner = "Le document est prêt : signez-le dans « Documents », puis revenez ici et touchez à nouveau le bouton."

    /// Une preuve S2 se signe avec un document ; les autres accords se répondent directement.
    public static func seSigne(_ a: MonAccord) -> Bool { a.preuveMin == "S2" }

    /// Langue du compte si le texte existe dans cette langue, sinon le français.
    public static func langueInitiale(_ a: MonAccord) -> String {
        if let l = a.languePreferee, a.traductions.contains(where: { $0.langue == l }) { return l }
        return "fr"
    }

    public static func texte(_ a: MonAccord, langue: String) -> String {
        a.traductions.first { $0.langue == langue }?.texte ?? a.texte
    }

    public static func nomLangue(_ code: String) -> String {
        Locale(identifier: code).localizedString(forLanguageCode: code)?.capitalized ?? code
    }

    /// Choix proposé au départ : ma décision connue ; rien pour un usage jamais décidé ou à renouveler (il faut décider).
    public static func choixInitial(_ a: MonAccord) -> [String: Bool] {
        var r: [String: Bool] = [:]
        for u in a.usages { if let d = u.maDecision, !u.aRenouveler { r[u.code] = d } }
        return r
    }

    /// Tous les usages doivent avoir un choix explicite avant l'envoi (jamais d'accord par défaut).
    public static func complet(_ a: MonAccord, _ choix: [String: Bool]) -> Bool {
        !a.usages.isEmpty && a.usages.allSatisfy { choix[$0.code] != nil }
    }

    /// Rien à envoyer si le choix est identique à ma décision déjà enregistrée.
    public static func modifie(_ a: MonAccord, _ choix: [String: Bool]) -> Bool {
        a.usages.contains { choix[$0.code] != $0.maDecision || $0.aRenouveler }
    }

    public static func corps(_ a: MonAccord, eleveId: String?, _ choix: [String: Bool]) -> DecisionBody {
        DecisionBody(objetCode: a.objetCode, eleveId: eleveId, usages: a.usages.compactMap { u in choix[u.code].map { ChoixUsageBody(code: u.code, accorde: $0) } })
    }

    public static func corpsRetrait(_ a: MonAccord, eleveId: String?) -> RetraitBody { RetraitBody(objetCode: a.objetCode, eleveId: eleveId) }

    /// Un retrait n'a de sens que s'il existe un accord donné.
    public static func retraitPossible(_ a: MonAccord) -> Bool { a.usages.contains { $0.maDecision == true } }

    public static func libelleUsage(_ u: MonUsage, fuseau: TimeZone = .current) -> String {
        func jour() -> String {
            guard let d = u.decideLe else { return "" }
            let t = Individu.dateHeure(d, fuseau: fuseau)
            return " le " + (t.components(separatedBy: " à").first ?? t)
        }
        if u.aRenouveler { return "À renouveler" }
        if u.maDecision == true { return "Accordé" + jour() }
        if u.maDecision == false { return "Refusé" + jour() }
        return "À décider"
    }

    /// Nombre d'usages qui attendent une décision (pastille).
    public static func aDecider(_ l: [MesAccordsSujet]) -> Int {
        l.reduce(0) { $0 + $1.accords.reduce(0) { $0 + $1.usages.filter { $0.maDecision == nil || $0.aRenouveler }.count } }
    }

    public static func intentionDecider(_ c: DecisionBody) -> String {
        "accord:\(c.objetCode):\(c.eleveId ?? ""):" + c.usages.map { "\($0.code)=\($0.accorde)" }.joined(separator: ",")
    }

    public static func intentionRetirer(_ c: RetraitBody) -> String { "accord-retrait:\(c.objetCode):\(c.eleveId ?? "")" }

    public static func libelleResultat(retrait: Bool) -> String { retrait ? "Votre accord est retiré." : "Votre choix est enregistré." }
}

public extension ApiClient {
    func mesAccords() async throws -> [MesAccordsSujet] { try await get("/accords/mes") }

    /// Prévenir l'établissement sans changer la réponse (FRM-119, FRM-282) : `nature` vaut `erreur` ou `refus`.
    func signalerAccord(_ objetCode: String, eleveId: String?, nature: String, cle: String? = nil) async throws {
        var corps = ["objet_code": objetCode, "nature": nature]
        if let eleveId { corps["eleve_id"] = eleveId }
        _ = try await envoyer("POST", "/accords/mes/signaler", corps: try Self.encodeur.encode(corps), cle: cle)
    }

    /// `cle` : même clé pour la même décision tant que l'issue est incertaine (voir `ClesIntention`).
    func deciderAccord(_ corps: DecisionBody, cle: String? = nil) async throws -> MaDecision {
        try decoder(try await envoyer("POST", "/accords/decider", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func preparerSignatureAccord(_ corps: DecisionBody) async throws -> DemandeSignatureAccord {
        try decoder(try await envoyer("POST", "/accords/signature/preparer", corps: try Self.encodeur.encode(corps)))
    }

    func conclureSignatureAccord(_ demandeId: String) async throws -> MaDecision {
        try decoder(try await envoyer("POST", "/accords/signature/conclure", corps: try Self.encodeur.encode(ConclusionSignatureBody(demandeId: demandeId))))
    }

    func retirerAccord(_ corps: RetraitBody, cle: String? = nil) async throws -> MaDecision {
        try decoder(try await envoyer("POST", "/accords/retirer", corps: try Self.encodeur.encode(corps), cle: cle))
    }
}
