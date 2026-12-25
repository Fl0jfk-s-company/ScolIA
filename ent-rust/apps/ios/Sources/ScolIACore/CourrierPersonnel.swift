import Foundation

/// « Mon courrier » (documents, socle 7, lot D12) : miroir de `CourrierPersonnel.kt`. Le personnel du courrier (droit
/// `documents.courrier.gerer`, le seul droit d'action du registre) retrouve les courriers arrivés qui lui sont affectés,
/// les marque « traité » ou « classé » et voit les courriers en retard de l'établissement. Le serveur décide de tout
/// (affectation, sensibilité C3, droit) ; enregistrement, affectation, scan et départs restent sur le web (D-003).
/// Les noms de correspondants ne sont jamais gardés hors ligne.
public extension Module {
    static let courrier = Module(id: "courrier", titre: "Mon courrier", ordre: 240, symbole: "envelope")
}

public enum CourrierPersonnel {
    /// Droit de gérer le courrier (affichage seulement, le serveur juge).
    public static let droitGerer = "documents.courrier.gerer"

    public static let declaration = DeclarationModule(.courrier) { c in c.profil == .personnel && c.a(droitGerer) }

    public static let messageCoupure = "Le changement n'est peut-être pas parti. Réessayez : il ne sera pas enregistré deux fois."

    public enum Suite: String, CaseIterable, Sendable {
        case traite, classe
        public var libelle: String { self == .traite ? "Traité" : "Classé" }
        public var bouton: String { self == .traite ? "Marquer traité" : "Classer" }
    }

    /// `2026-10-05` devient `05/10/2026` ; une valeur illisible est rendue telle quelle.
    public static func jour(_ iso: String) -> String {
        let p = iso.prefix(10).split(separator: "-")
        return p.count == 3 ? "\(p[2])/\(p[1])/\(p[0])" : iso
    }

    /// `A-2026-0001 · Mairie · reçu le 05/10/2026`.
    public static func titre(_ c: CourrierRecu) -> String {
        [c.numero, c.correspondant, "reçu le \(jour(c.dateCourrier))"].filter { !$0.isEmpty }.joined(separator: " · ")
    }

    /// Objet, service d'affectation et mention « confidentiel » pour un courrier C3.
    public static func detail(_ c: CourrierRecu) -> String {
        var p: [String] = []
        if !c.objet.isEmpty { p.append(c.objet) }
        if let s = c.service, !s.isEmpty { p.append("service : \(s)") }
        if c.sensibilite == "C3" { p.append("confidentiel") }
        return p.joined(separator: " · ")
    }

    public static func libelleSuite(_ code: String) -> String {
        switch code {
        case "a_traiter": return "À traiter"
        case "traite": return "Traité"
        case "classe": return "Classé"
        default: return code
        }
    }

    /// Un courrier n'avance jamais en arrière : seul « à traiter » se change.
    public static func peutChanger(_ c: CourrierRecu) -> Bool { c.suite == "a_traiter" }

    public static func confirmation(_ c: CourrierRecu, _ s: Suite) -> String {
        "\(s.bouton) le courrier \(c.numero) ? Il ne reviendra pas dans « à traiter »."
    }

    /// Clé d'intention : même courrier, même suite, tant que l'issue est incertaine.
    public static func intention(_ id: String, _ s: Suite) -> String { "courrier-suite:\(id):\(s.rawValue)" }

    public static func resultat(_ c: CourrierRecu) -> String { "Courrier \(c.numero) : \(libelleSuite(c.suite).lowercased())." }
}

// MARK: - Courrier (documents, socle 7, lot D12)
// Source : `ent-types/src/documents_courrier.rs` (`CourrierDto`) ; routes de `ent-api/src/documents_courrier.rs`.

/// Une ligne du registre du courrier, telle que la voit son destinataire.
public struct CourrierRecu: Codable, Identifiable, Equatable, Sendable {
    public let id: String
    /// `arrivee` ou `depart`.
    public let sens: String
    public let numero: String
    public let dateCourrier: String
    public let correspondant: String
    public let objet: String
    /// `C1`, `C2` ou `C3`.
    public let sensibilite: String
    public let service: String?
    /// `a_traiter`, `traite` ou `classe`.
    public let suite: String
    public let traiteLe: String?

    public init(id: String, sens: String = "arrivee", numero: String = "", dateCourrier: String, correspondant: String = "", objet: String = "",
                sensibilite: String = "C2", service: String? = nil, suite: String = "a_traiter", traiteLe: String? = nil) {
        self.id = id
        self.sens = sens
        self.numero = numero
        self.dateCourrier = dateCourrier
        self.correspondant = correspondant
        self.objet = objet
        self.sensibilite = sensibilite
        self.service = service
        self.suite = suite
        self.traiteLe = traiteLe
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        sens = try c.decodeIfPresent(String.self, forKey: .sens) ?? "arrivee"
        numero = try c.decodeIfPresent(String.self, forKey: .numero) ?? ""
        dateCourrier = try c.decode(String.self, forKey: .dateCourrier)
        correspondant = try c.decodeIfPresent(String.self, forKey: .correspondant) ?? ""
        objet = try c.decodeIfPresent(String.self, forKey: .objet) ?? ""
        sensibilite = try c.decodeIfPresent(String.self, forKey: .sensibilite) ?? "C2"
        service = try c.decodeIfPresent(String.self, forKey: .service)
        suite = try c.decodeIfPresent(String.self, forKey: .suite) ?? "a_traiter"
        traiteLe = try c.decodeIfPresent(String.self, forKey: .traiteLe)
    }
}

public extension ApiClient {
    // MARK: Courrier (documents, socle 7, lot D12)

    /// Courriers arrivés affectés à moi et encore à traiter.
    func monCourrier() async throws -> [CourrierRecu] { try await get("/documents/courrier/mon") }

    /// Courriers arrivés « à traiter » depuis trop longtemps (droit `documents.courrier.gerer`).
    func courriersEnRetard() async throws -> [CourrierRecu] { try await get("/documents/courrier/en-retard") }

    /// Suite donnée à un courrier : traité ou classé. `cle` : même clé tant que l'issue est incertaine.
    func changerSuiteCourrier(_ id: String, _ suite: CourrierPersonnel.Suite, cle: String? = nil) async throws -> CourrierRecu {
        try await post("/documents/courrier/\(seg(id))/suite", ["suite": suite.rawValue], cle: cle)
    }
}
