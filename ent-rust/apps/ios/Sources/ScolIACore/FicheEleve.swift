import Foundation

// Fiche élève allégée (socle 2, lot E10), miroir de `FicheEleve.kt`. Sources : `ent-types/src/eleve_synthese.rs` ; routes
// `GET /eleves/liste`, `GET /eleves/{id}`, `GET /eleves/{id}/synthese` (déjà versées). Jamais l'état civil complet ni les
// identifiants : `EleveAllege` n'a aucun champ pour l'INE, le sexe, la date de naissance, le badge ni la sortie ; même si
// le serveur les rendait, l'appli ne les décode pas. Jamais de cache hors ligne.

public struct EleveLigne: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let prenom: String
    public let nom: String
    public let classe: String?
    public let statut: String
    public init(id: String, prenom: String, nom: String, classe: String? = nil, statut: String = "actif") {
        self.id = id; self.prenom = prenom; self.nom = nom; self.classe = classe; self.statut = statut
    }
}

public struct EleveListe: Decodable, Equatable, Sendable {
    public let eleves: [EleveLigne]
    public let total: Int
    public let decalage: Int
    public let limite: Int
    public let tronque: Bool
    public let portee: String
    public let classes: [String]

    enum CodingKeys: String, CodingKey { case eleves, total, decalage, limite, tronque, portee, classes }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        eleves = try c.decodeIfPresent([EleveLigne].self, forKey: .eleves) ?? []
        total = try c.decodeIfPresent(Int.self, forKey: .total) ?? 0
        decalage = try c.decodeIfPresent(Int.self, forKey: .decalage) ?? 0
        limite = try c.decodeIfPresent(Int.self, forKey: .limite) ?? 0
        tronque = try c.decodeIfPresent(Bool.self, forKey: .tronque) ?? false
        portee = try c.decodeIfPresent(String.self, forKey: .portee) ?? "perimetre"
        classes = try c.decodeIfPresent([String].self, forKey: .classes) ?? []
    }

    public init(eleves: [EleveLigne] = [], total: Int = 0, decalage: Int = 0, limite: Int = 0, tronque: Bool = false) {
        self.eleves = eleves; self.total = total; self.decalage = decalage; self.limite = limite
        self.tronque = tronque; self.portee = "perimetre"; self.classes = []
    }
}

/// `GET /eleves/{id}` réduit à l'allégé : désignation, classe, régime, site. Rien d'autre n'est décodé.
public struct EleveAllege: Decodable, Equatable, Sendable {
    public let id: String
    public let nom: String
    public let prenom: String
    public let status: String
    public let classe: String?
    public let regime: String?
    public let site: String?
}

public struct Pastille: Decodable, Equatable, Sendable {
    public let code: String
    public let domaine: String
    public let libelle: String
    public let gravite: String
    public let valeurCode: String?
    public let valeurDate: String?
    public let du: String?

    enum CodingKeys: String, CodingKey { case code, domaine, libelle, gravite, valeurCode, valeurDate, du }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        code = try c.decode(String.self, forKey: .code)
        domaine = try c.decodeIfPresent(String.self, forKey: .domaine) ?? ""
        libelle = try c.decode(String.self, forKey: .libelle)
        gravite = try c.decodeIfPresent(String.self, forKey: .gravite) ?? "information"
        valeurCode = try c.decodeIfPresent(String.self, forKey: .valeurCode)
        valeurDate = try c.decodeIfPresent(String.self, forKey: .valeurDate)
        du = try c.decodeIfPresent(String.self, forKey: .du)
    }

    public init(code: String, libelle: String, gravite: String = "information", domaine: String = "", valeurCode: String? = nil, valeurDate: String? = nil, du: String? = nil) {
        self.code = code; self.domaine = domaine; self.libelle = libelle; self.gravite = gravite
        self.valeurCode = valeurCode; self.valeurDate = valeurDate; self.du = du
    }
}

/// `GET /eleves/{id}/synthese` : seules les pastilles sont reprises (les tuiles renvoient vers des écrans du web).
public struct SyntheseEleve: Decodable, Equatable, Sendable {
    public let eleveId: String
    public let pastilles: [Pastille]
}

public extension ApiClient {
    func listerEleves(_ terme: String, decalage: Int = 0, limite: Int = FicheEleve.page) async throws -> EleveListe {
        try await get("/eleves/liste?q=\(q(terme.trimmingCharacters(in: .whitespaces)))&limite=\(limite)&decalage=\(decalage)")
    }

    func ficheEleve(_ id: String) async throws -> EleveAllege { try await get("/eleves/\(seg(id))") }

    func syntheseEleve(_ id: String) async throws -> SyntheseEleve { try await get("/eleves/\(seg(id))/synthese") }
}

public enum FicheEleve {
    public static let page = 30

    /// Au moins deux caractères pour chercher un nom ; vide = les premiers élèves de ma portée.
    public static func termeRecevable(_ q: String) -> Bool {
        let t = q.trimmingCharacters(in: .whitespacesAndNewlines)
        return t.isEmpty || t.unicodeScalars.count >= 2
    }

    public static func libelleStatut(_ s: String) -> String {
        switch s {
        case "actif": return "Inscrit"
        case "preinscrit": return "Préinscrit"
        case "sorti": return "Sorti"
        default: return s
        }
    }

    public static func libelleGravite(_ g: String) -> String {
        switch g {
        case "alerte": return "Alerte"
        case "attention": return "Attention"
        case "information": return "Information"
        default: return g
        }
    }

    /// Alerte d'abord (le serveur les rend déjà ainsi ; l'ordre est reposé ici pour ne pas en dépendre). Tri stable.
    public static func ordonnees(_ l: [Pastille]) -> [Pastille] {
        let rang = ["alerte", "attention", "information"]
        func r(_ p: Pastille) -> Int { rang.firstIndex(of: p.gravite) ?? rang.count }
        return l.enumerated().sorted { (r($0.element), $0.offset) < (r($1.element), $1.offset) }.map(\.element)
    }

    /// « jusqu'au 12/01/2027 » quand la pastille porte une échéance.
    public static func echeance(_ p: Pastille, dateFr: (String) -> String) -> String? {
        p.valeurDate.map { "jusqu'au \(dateFr($0))" }
    }

    public static func nomComplet(_ l: EleveLigne) -> String { "\(l.prenom) \(l.nom)" }

    public static func encore(_ l: EleveListe) -> Bool { l.decalage + l.eleves.count < l.total }

    public static func resume(_ l: EleveListe) -> String {
        if l.eleves.isEmpty { return "Aucun élève." }
        if l.tronque || encore(l) { return "\(l.eleves.count + l.decalage) sur \(l.total) : précisez la recherche ou chargez la suite." }
        return l.total == 1 ? "1 élève" : "\(l.total) élèves"
    }
}
