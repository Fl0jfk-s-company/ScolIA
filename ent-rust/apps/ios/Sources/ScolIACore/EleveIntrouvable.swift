import Foundation

// MARK: Élève introuvable (socle 14), miroir de `EleveIntrouvable.kt`. Alertes simulées : rien n'est envoyé.

public struct Recherche: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let eleveId: String
    public let eleveLabel: String
    public let origine: String
    public let signaleLe: String
    public let clotureLe: String?
    public let issue: String?
    public let compteRendu: String?
}

public struct LieuConnu: Codable, Equatable, Hashable, Sendable {
    public let source: String
    public let heure: String
    public let libelle: String
}

public struct ContactRecherche: Codable, Equatable, Hashable, Sendable {
    public let nom: String
    public let relation: String
    public let telephone: String?
    public let telephone2: String?
}

public struct ControleRecherche: Codable, Equatable, Hashable, Sendable {
    public let code: String
    public let faite: Bool
}

public struct EtapeRecherche: Codable, Equatable, Hashable, Sendable {
    public let code: String
    public let note: String
    public let faitLe: String
}

public struct RechercheDetail: Codable, Equatable, Sendable {
    public let recherche: Recherche
    public let lieux: [LieuConnu]
    public let contacts: [ContactRecherche]
    public let controle: [ControleRecherche]
    public let etapes: [EtapeRecherche]
}

public struct RechercheOuverture: Codable, Equatable, Sendable {
    public let eleveId: String
    public let origine: String
    public init(eleveId: String, origine: String) { self.eleveId = eleveId; self.origine = origine }
}

public struct EtapeSaisie: Codable, Equatable, Sendable {
    public let code: String
    public let note: String
    public init(code: String, note: String) { self.code = code; self.note = note }
}

public struct ClotureRecherche: Codable, Equatable, Sendable {
    public let issue: String
    public let compteRendu: String
    public init(issue: String, compteRendu: String) { self.issue = issue; self.compteRendu = compteRendu }
}

public extension Module {
    static let eleveIntrouvable = Module(id: "eleveIntrouvable", titre: "Élève introuvable", ordre: 115, symbole: "magnifyingglass.circle")
}

public enum EleveIntrouvable {
    /// `accueil.alerte` ou `sorties.controler`, portée établissement.
    public static let declaration = DeclarationModule(.eleveIntrouvable, priorite: 12) { c in
        c.profil == .personnel && (c.aEtablissement("accueil.alerte") || c.aEtablissement("sorties.controler"))
    }

    public static let origines = [("appel", "Un appel"), ("portail", "Le portail"), ("autre", "Autre")]
    public static let etapes = [
        ("verifier_appel", "Vérifier l'appel et la salle"),
        ("appeler_infirmerie", "Appeler l'infirmerie"),
        ("verifier_sorties", "Vérifier les sorties"),
        ("chercher_locaux", "Chercher dans les locaux"),
        ("appeler_eleve", "Appeler l'élève"),
        ("appeler_responsables", "Appeler les responsables"),
        ("prevenir_direction", "Prévenir la direction"),
        ("alerte_simulee", "Alerte simulée (rien n'est envoyé)"),
        ("appeler_autorites", "Appeler les autorités"),
        ("autre", "Autre"),
    ]
    public static let issues = [
        ("retrouve", "Élève retrouvé"),
        ("sortie_autorisee", "Sortie autorisée"),
        ("avec_la_famille", "Avec sa famille"),
        ("autorites_saisies", "Autorités saisies"),
        ("fausse_alerte", "Fausse alerte"),
    ]

    public static func libelle(_ liste: [(String, String)], _ code: String) -> String {
        liste.first { $0.0 == code }?.1 ?? code
    }
}

public extension ApiClient {
    func recherchesEleves() async throws -> [Recherche] { try await get("/accueil/recherches") }

    func rechercheEleve(_ id: String) async throws -> RechercheDetail { try await get("/accueil/recherches/\(seg(id))") }

    func ouvrirRecherche(_ corps: RechercheOuverture, cle: String? = nil) async throws -> RechercheDetail {
        try decoder(try await envoyer("POST", "/accueil/recherches", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func noterEtapeRecherche(_ id: String, _ corps: EtapeSaisie, cle: String? = nil) async throws -> RechercheDetail {
        try decoder(try await envoyer("POST", "/accueil/recherches/\(seg(id))/etapes", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func cloreRecherche(_ id: String, _ corps: ClotureRecherche, cle: String? = nil) async throws -> RechercheDetail {
        try decoder(try await envoyer("POST", "/accueil/recherches/\(seg(id))/cloture", corps: try Self.encodeur.encode(corps), cle: cle))
    }
}
