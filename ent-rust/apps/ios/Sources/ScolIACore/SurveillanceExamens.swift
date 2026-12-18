import Foundation

// Surveillance d'examen, côté personnel (socle 38, lot EX16 mobile ; EXA-421), miroir de `SurveillanceExamens.kt`. Sources :
// `ent-db/src/examens_ex4.rs` (`MaSurveillance`), `ent-db/src/examens_ex6.rs`, `ent-api/src/examens_ex4.rs` et `examens_ex6.rs`.
// Le surveillant voit sa salle, pointe les candidats, signale un incident ; le serveur juge (R-EX12) : jamais le motif d'un
// aménagement, seulement les codes des mesures. Aucun cache hors ligne dans ce lot. Hors du lot : erratum reçu en salle (EXA-422).

public struct MaSurveillance: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let salleEpreuveId: String
    public let epreuveId: String
    public let libelleEpreuve: String
    public let salle: String
    public let role: String
    public let debut: String
    public let fin: String
    public init(id: String, salleEpreuveId: String, epreuveId: String, libelleEpreuve: String, salle: String, role: String, debut: String, fin: String) {
        self.id = id; self.salleEpreuveId = salleEpreuveId; self.epreuveId = epreuveId; self.libelleEpreuve = libelleEpreuve
        self.salle = salle; self.role = role; self.debut = debut; self.fin = fin
    }
}

public struct LigneAppelExamen: Decodable, Equatable, Identifiable, Sendable {
    public let candidatId: String
    public let eleveId: String
    public let nom: String
    public let prenom: String
    public let numeroTable: Int
    public let statut: String?
    public let arriveLe: String?
    public let sortieLe: String?
    public let copieRendue: Bool
    public let mesures: [String]
    public var id: String { candidatId }
    public init(candidatId: String, eleveId: String, nom: String, prenom: String, numeroTable: Int, statut: String? = nil, arriveLe: String? = nil, sortieLe: String? = nil, copieRendue: Bool = false, mesures: [String] = []) {
        self.candidatId = candidatId; self.eleveId = eleveId; self.nom = nom; self.prenom = prenom; self.numeroTable = numeroTable
        self.statut = statut; self.arriveLe = arriveLe; self.sortieLe = sortieLe; self.copieRendue = copieRendue; self.mesures = mesures
    }
    enum CodingKeys: String, CodingKey { case candidatId, eleveId, nom, prenom, numeroTable, statut, arriveLe, sortieLe, copieRendue, mesures }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        candidatId = try c.decode(String.self, forKey: .candidatId)
        eleveId = try c.decode(String.self, forKey: .eleveId)
        nom = try c.decode(String.self, forKey: .nom)
        prenom = try c.decode(String.self, forKey: .prenom)
        numeroTable = try c.decode(Int.self, forKey: .numeroTable)
        statut = try c.decodeIfPresent(String.self, forKey: .statut)
        arriveLe = try c.decodeIfPresent(String.self, forKey: .arriveLe)
        sortieLe = try c.decodeIfPresent(String.self, forKey: .sortieLe)
        copieRendue = try c.decodeIfPresent(Bool.self, forKey: .copieRendue) ?? false
        mesures = try c.decodeIfPresent([String].self, forKey: .mesures) ?? []
    }
}

struct EmargementBody: Encodable, Sendable { let statut: String }
struct SortieBody: Encodable, Sendable { let copieRendue: Bool; let abandon: Bool }

public struct IncidentBody: Encodable, Equatable, Sendable {
    public let salleEpreuveId: String?
    public let nature: String
    public let description: String
}

public struct CreeIncident: Decodable, Equatable, Sendable { public let id: String }

/// Un choix (code, libellé).
public struct ChoixExamen: Identifiable, Equatable, Sendable {
    public let code: String
    public let libelle: String
    public var id: String { code }
    init(_ code: String, _ libelle: String) { self.code = code; self.libelle = libelle }
}

public enum SurveillanceExamens {
    public static let descriptionMax = 600

    public static let statuts: [ChoixExamen] = [ChoixExamen("present", "Présent"), ChoixExamen("retard", "En retard"), ChoixExamen("absent", "Absent")]

    public static let naturesIncident: [ChoixExamen] = [
        ChoixExamen("malaise", "Malaise"), ChoixExamen("sortie", "Sortie"), ChoixExamen("materiel", "Matériel"),
        ChoixExamen("sujet_errone", "Sujet erroné"), ChoixExamen("alerte", "Alerte"), ChoixExamen("autre", "Autre"),
    ]

    public static func libelleStatut(_ code: String?) -> String {
        guard let code else { return "Pas encore pointé" }
        return statuts.first { $0.code == code }?.libelle ?? "Inconnu"
    }

    public static func libelleRole(_ code: String) -> String {
        switch code {
        case "surveillant": return "Surveillant"
        case "secretaire": return "Secrétaire"
        case "lecteur": return "Lecteur"
        case "appariteur": return "Appariteur"
        default: return code
        }
    }

    /// Libellé d'une mesure à appliquer (code du catalogue d'accompagnement), jamais son motif.
    public static func libelleMesure(_ code: String) -> String {
        switch code {
        case "tiers_temps": return "Tiers-temps"
        case "salle_separee": return "Salle séparée"
        case "ordinateur": return "Ordinateur"
        case "secretaire": return "Secrétaire"
        case "lecteur": return "Lecteur"
        case "agrandi": return "Sujet agrandi"
        default:
            let t = code.replacingOccurrences(of: "_", with: " ")
            return t.prefix(1).uppercased() + t.dropFirst()
        }
    }

    private static func instant(_ iso: String) -> Date? {
        let avecFraction = ISO8601DateFormatter()
        avecFraction.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        if let d = avecFraction.date(from: iso) { return d }
        let simple = ISO8601DateFormatter()
        simple.formatOptions = [.withInternetDateTime]
        return simple.date(from: iso)
    }

    public static func dateHeure(_ iso: String) -> String {
        guard let d = instant(iso) else { return iso }
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = TimeZone(identifier: "Europe/Paris")
        f.dateFormat = "dd/MM/yyyy 'à' HH:mm"
        return f.string(from: d)
    }

    public static func titre(_ s: MaSurveillance) -> String { "\(s.libelleEpreuve) · salle \(s.salle)" }

    public static func detail(_ s: MaSurveillance) -> String {
        let fin = dateHeure(s.fin)
        let heureFin = fin.components(separatedBy: "à ").last ?? fin
        return "\(libelleRole(s.role)) · \(dateHeure(s.debut)) à \(heureFin)"
    }

    public static func ordonner(_ l: [MaSurveillance]) -> [MaSurveillance] { l.sorted { $0.debut < $1.debut } }
    public static func ordonnerAppel(_ l: [LigneAppelExamen]) -> [LigneAppelExamen] { l.sorted { $0.numeroTable < $1.numeroTable } }
    public static func nomComplet(_ c: LigneAppelExamen) -> String { "\(c.prenom) \(c.nom)" }

    public static func resume(_ l: [LigneAppelExamen]) -> String {
        let presents = l.filter { $0.statut == "present" || $0.statut == "retard" }.count
        let absents = l.filter { $0.statut == "absent" }.count
        let restants = l.filter { $0.statut == nil }.count
        return "\(presents) présent(s) sur \(l.count), \(absents) absent(s), \(restants) à pointer"
    }

    /// Un candidat présent et pas encore sorti peut quitter la salle ; un absent ou un non pointé, non.
    public static func peutSortir(_ c: LigneAppelExamen) -> Bool { (c.statut == "present" || c.statut == "retard") && c.sortieLe == nil }

    public static func erreurIncident(_ description: String) -> String? {
        let t = description.trimmingCharacters(in: .whitespacesAndNewlines)
        if t.isEmpty { return "Décris ce qui s'est passé." }
        if t.count > descriptionMax { return "La description est trop longue." }
        return nil
    }

    public static func corpsIncident(salleEpreuveId: String?, nature: String, description: String) -> IncidentBody {
        IncidentBody(salleEpreuveId: salleEpreuveId, nature: nature, description: description.trimmingCharacters(in: .whitespacesAndNewlines))
    }

    public static func intentionEmargement(_ candidat: String, _ statut: String) -> String { "exa-emargement:\(candidat):\(statut)" }
    public static func intentionSortie(_ candidat: String, abandon: Bool) -> String { "exa-sortie:\(candidat):\(abandon)" }
    public static func intentionIncident(_ c: IncidentBody) -> String { "exa-incident:\(c.salleEpreuveId ?? ""):\(c.nature):\(c.description)" }
}

public extension ApiClient {
    func mesSurveillancesExamen() async throws -> [MaSurveillance] { try await get("/examens/mes-surveillances") }
    func appelSalleExamen(_ salleEpreuveId: String) async throws -> [LigneAppelExamen] { try await get("/examens/salles/\(seg(salleEpreuveId))/appel") }

    func emargerCandidat(_ candidatId: String, statut: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/examens/candidats/\(seg(candidatId))/emargement", corps: try Self.encodeur.encode(EmargementBody(statut: statut)), cle: cle)
    }

    func sortieCandidat(_ candidatId: String, copieRendue: Bool, abandon: Bool, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/examens/candidats/\(seg(candidatId))/sortie", corps: try Self.encodeur.encode(SortieBody(copieRendue: copieRendue, abandon: abandon)), cle: cle)
    }

    func signalerIncidentExamen(_ epreuveId: String, _ corps: IncidentBody, cle: String? = nil) async throws -> CreeIncident {
        try decoder(try await envoyer("POST", "/examens/epreuves/\(seg(epreuveId))/incidents", corps: try Self.encodeur.encode(corps), cle: cle))
    }
}

// MARK: - Module (registre)

extension Module {
    /// « Surveillance d'examen » (socle 38, EX16) : le surveillant voit sa salle, pointe les candidats et signale un incident.
    public static let surveillanceExamen = Module(id: "surveillanceExamen", titre: "Surveillance d'examen", ordre: 234, symbole: "checklist")
}

extension DeclarationModule {
    public static let surveillanceExamen = DeclarationModule(.surveillanceExamen) {
        $0.profil == .personnel && ($0.enseigne || $0.a("examens.session_gerer"))
    }
}
