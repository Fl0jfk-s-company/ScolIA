import Foundation

// Surveillance d'examen, côté personnel (socle 38, lot EX16 mobile ; EXA-421), miroir de `SurveillanceExamens.kt`. Sources :
// `ent-db/src/examens_ex4.rs` (`MaSurveillance`), `ent-db/src/examens_ex6.rs`, `ent-api/src/examens_ex4.rs` et `examens_ex6.rs`.
// Le surveillant voit sa salle, pointe les candidats, signale un incident ; le serveur juge (R-EX12) : jamais le motif d'un
// aménagement, seulement les codes des mesures. Aucun cache hors ligne dans ce lot.
// Erratum reçu en salle (EXA-422) : `ent-db/src/examens_errata.rs`, `GET /examens/mes-errata`, `POST /examens/errata/{id}/lu`. La gestion
// publie une correction du sujet ; le surveillant la lit dans sa salle et accuse réception (un seul accusé, rejouable sans effet).

/// Ancien sujet de la banque de l'établissement (personnel seulement ; chaque téléchargement est journalisé).
public struct SujetBanque: Decodable, Equatable, Identifiable, Sendable {
    public let sujetId: String
    public let epreuve: String
    public let matiere: String?
    public let session: String
    public let variante: String
    public var id: String { sujetId }
}

public struct LienSujet: Decodable, Equatable, Sendable {
    public let url: String
}

public struct MaSurveillance: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let salleEpreuveId: String
    public let epreuveId: String
    public let libelleEpreuve: String
    public let salle: String
    public let role: String
    public let debut: String
    public let fin: String
    public let echangeDemande: Bool
    public init(id: String, salleEpreuveId: String, epreuveId: String, libelleEpreuve: String, salle: String, role: String, debut: String, fin: String, echangeDemande: Bool = false) {
        self.id = id; self.salleEpreuveId = salleEpreuveId; self.epreuveId = epreuveId; self.libelleEpreuve = libelleEpreuve
        self.salle = salle; self.role = role; self.debut = debut; self.fin = fin; self.echangeDemande = echangeDemande
    }
    enum CodingKeys: String, CodingKey { case id, salleEpreuveId, epreuveId, libelleEpreuve, salle, role, debut, fin, echangeDemande }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        salleEpreuveId = try c.decode(String.self, forKey: .salleEpreuveId)
        epreuveId = try c.decode(String.self, forKey: .epreuveId)
        libelleEpreuve = try c.decode(String.self, forKey: .libelleEpreuve)
        salle = try c.decode(String.self, forKey: .salle)
        role = try c.decode(String.self, forKey: .role)
        debut = try c.decode(String.self, forKey: .debut)
        fin = try c.decode(String.self, forKey: .fin)
        echangeDemande = try c.decodeIfPresent(Bool.self, forKey: .echangeDemande) ?? false
    }
}

/// Une surveillance qu'un collègue propose de céder (`GET /examens/echanges`, EXA-152).
public struct EchangeOuvert: Decodable, Equatable, Identifiable, Sendable {
    public let surveillanceId: String
    public let demandeur: String
    public let libelleEpreuve: String
    public let salle: String
    public let role: String
    public let debut: String
    public let fin: String
    public var id: String { surveillanceId }
}

struct EchangeBody: Encodable, Sendable { let demander: Bool }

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
    /// Arrivé après le retard admis par l'établissement.
    public let retardHorsDelai: Bool
    public var id: String { candidatId }
    public init(candidatId: String, eleveId: String, nom: String, prenom: String, numeroTable: Int, statut: String? = nil, arriveLe: String? = nil, sortieLe: String? = nil, copieRendue: Bool = false, mesures: [String] = [], retardHorsDelai: Bool = false) {
        self.candidatId = candidatId; self.eleveId = eleveId; self.nom = nom; self.prenom = prenom; self.numeroTable = numeroTable
        self.statut = statut; self.arriveLe = arriveLe; self.sortieLe = sortieLe; self.copieRendue = copieRendue; self.mesures = mesures
        self.retardHorsDelai = retardHorsDelai
    }
    enum CodingKeys: String, CodingKey { case candidatId, eleveId, nom, prenom, numeroTable, statut, arriveLe, sortieLe, copieRendue, mesures, retardHorsDelai }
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
        retardHorsDelai = try c.decodeIfPresent(Bool.self, forKey: .retardHorsDelai) ?? false
    }
}

/// Un erratum reçu en salle (`GET /examens/mes-errata`) : une correction du sujet, numérotée par épreuve.
public struct ErratumExamen: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let epreuveId: String
    public let libelleEpreuve: String
    public let numero: Int
    public let texte: String
    public let publieLe: String
    public let lu: Bool
    public init(id: String, epreuveId: String, libelleEpreuve: String, numero: Int, texte: String, publieLe: String, lu: Bool = false) {
        self.id = id; self.epreuveId = epreuveId; self.libelleEpreuve = libelleEpreuve; self.numero = numero; self.texte = texte
        self.publieLe = publieLe; self.lu = lu
    }
    enum CodingKeys: String, CodingKey { case id, epreuveId, libelleEpreuve, numero, texte, publieLe, lu }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        epreuveId = try c.decode(String.self, forKey: .epreuveId)
        libelleEpreuve = try c.decode(String.self, forKey: .libelleEpreuve)
        numero = try c.decode(Int.self, forKey: .numero)
        texte = try c.decode(String.self, forKey: .texte)
        publieLe = try c.decode(String.self, forKey: .publieLe)
        lu = try c.decodeIfPresent(Bool.self, forKey: .lu) ?? false
    }
}

struct EmargementBody: Encodable, Sendable {
    let statut: String
    var heure: String? = nil
    /// Rejeu d'un pointage pris sans réseau : heure du geste sur l'appareil.
    var saisiAppareilLe: String? = nil
}
struct SortieBody: Encodable, Sendable {
    let copieRendue: Bool
    let abandon: Bool
    var heure: String? = nil
    var saisiAppareilLe: String? = nil
}

/// Un geste d'émargement pas encore parti (`statut` : pointage ; `nil` : sortie). `le` : heure de l'appareil.
public struct GesteExamen: Codable, Equatable, Sendable {
    public let salle: String
    public let candidat: String
    public let statut: String?
    public let copie: Bool
    public let abandon: Bool
    public let le: String
    public var sortie: Bool { statut == nil }
    public init(salle: String, candidat: String, statut: String? = nil, copie: Bool = false, abandon: Bool = false, le: String) {
        self.salle = salle; self.candidat = candidat; self.statut = statut; self.copie = copie; self.abandon = abandon; self.le = le
    }
}

/// Gestes d'émargement non envoyés (logique pure). Un pointage et une sortie au plus par candidat ; le dernier l'emporte sans
/// changer de place, pour que le pointage parte avant la sortie. La persistance chiffrée est celle de l'application.
public final class JournalExamen: @unchecked Sendable {
    private var liste: [GesteExamen] = []
    private let verrou = NSLock()
    public init() {}

    public func noter(_ g: GesteExamen) {
        verrou.lock(); defer { verrou.unlock() }
        // Absent : la sortie en attente n'a plus de sens.
        if g.statut == "absent" { liste.removeAll { $0.candidat == g.candidat && $0.sortie } }
        if let i = liste.firstIndex(where: { $0.candidat == g.candidat && $0.sortie == g.sortie }) {
            liste[i] = g
        } else {
            liste.append(g)
        }
    }

    public func retirer(_ g: GesteExamen) {
        verrou.lock(); defer { verrou.unlock() }
        liste.removeAll { $0 == g }
    }

    public func enAttente() -> [GesteExamen] {
        verrou.lock(); defer { verrou.unlock() }
        return liste
    }

    public func toutEffacer() {
        verrou.lock(); defer { verrou.unlock() }
        liste = []
    }

    public func exporter() throws -> Data { try JSONEncoder().encode(enAttente()) }

    public func importer(_ data: Data) throws {
        let l = try JSONDecoder().decode([GesteExamen].self, from: data)
        verrou.lock(); defer { verrou.unlock() }
        liste = l
    }
}

public struct EnvoiGestesExamen: Equatable, Sendable {
    public let envoyes: Int
    public let refuses: Int
    public let restants: Int
    public let motif: String?
}

public struct IncidentBody: Encodable, Equatable, Sendable {
    public let salleEpreuveId: String?
    public let nature: String
    public let description: String
}

public struct CreeIncident: Decodable, Equatable, Sendable { public let id: String }

public struct TempsCompenseBody: Encodable, Equatable, Sendable { public let minutes: Int; public let motif: String }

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

    public static func titreEchange(_ e: EchangeOuvert) -> String { "\(e.libelleEpreuve) · salle \(e.salle)" }

    public static func detailEchange(_ e: EchangeOuvert) -> String {
        let fin = dateHeure(e.fin)
        let heureFin = fin.components(separatedBy: "à ").last ?? fin
        return "\(libelleRole(e.role)) · \(dateHeure(e.debut)) à \(heureFin) · proposée par \(e.demandeur)"
    }

    public static func intentionEchange(_ surveillance: String, demander: Bool) -> String { "exa-echange:\(surveillance):\(demander)" }
    public static func intentionReprise(_ surveillance: String) -> String { "exa-reprise:\(surveillance)" }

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

    /// Errata d'une épreuve, les non lus d'abord, puis du plus récent au plus ancien.
    public static func erratasEpreuve(_ l: [ErratumExamen], epreuveId: String) -> [ErratumExamen] {
        l.filter { $0.epreuveId == epreuveId }.sorted { ($0.lu ? 1 : 0, -$0.numero) < ($1.lu ? 1 : 0, -$1.numero) }
    }

    public static func nbNonLus(_ l: [ErratumExamen], epreuveId: String? = nil) -> Int {
        l.filter { !$0.lu && (epreuveId == nil || $0.epreuveId == epreuveId) }.count
    }

    /// « 2 errata à lire » ; vide s'il n'y en a pas (rien à afficher).
    public static func libelleNonLus(_ n: Int) -> String {
        switch n {
        case 0: return ""
        case 1: return "1 erratum à lire"
        default: return "\(n) errata à lire"
        }
    }

    public static func titreErratum(_ e: ErratumExamen) -> String { "Erratum n° \(e.numero) · \(e.libelleEpreuve)" }

    public static func erreurIncident(_ description: String) -> String? {
        let t = description.trimmingCharacters(in: .whitespacesAndNewlines)
        if t.isEmpty { return "Décris ce qui s'est passé." }
        if t.count > descriptionMax { return "La description est trop longue." }
        return nil
    }

    public static func corpsIncident(salleEpreuveId: String?, nature: String, description: String) -> IncidentBody {
        IncidentBody(salleEpreuveId: salleEpreuveId, nature: nature, description: description.trimmingCharacters(in: .whitespacesAndNewlines))
    }

    public static func cheminAppel(_ salleEpreuveId: String) -> String { "/examens/salles/\(seg(salleEpreuveId))/appel" }
    public static let cheminSurveillances = "/examens/mes-surveillances"

    /// L'appel tel qu'il sera une fois les gestes gardés partis.
    public static func appliquer(_ lignes: [LigneAppelExamen], _ gestes: [GesteExamen]) -> [LigneAppelExamen] {
        lignes.map { l in
            gestes.filter { $0.candidat == l.candidatId }.reduce(l) { a, g in
                if let statut = g.statut {
                    return a.avec(statut: statut, sortieLe: statut == "absent" ? nil : a.sortieLe, copieRendue: a.copieRendue)
                }
                return a.avec(statut: g.abandon ? "abandon" : a.statut, sortieLe: g.le, copieRendue: g.copie)
            }
        }
    }

    public static func intentionEmargement(_ candidat: String, _ statut: String) -> String { "exa-emargement:\(candidat):\(statut)" }
    public static func intentionSortie(_ candidat: String, abandon: Bool) -> String { "exa-sortie:\(candidat):\(abandon)" }
    public static func intentionIncident(_ c: IncidentBody) -> String { "exa-incident:\(c.salleEpreuveId ?? ""):\(c.nature):\(c.description)" }
    public static func intentionErratumLu(_ erratumId: String) -> String { "exa-erratum-lu:\(erratumId)" }
    public static func intentionTemps(_ salle: String, _ c: TempsCompenseBody) -> String { "exa-temps:\(salle):\(c.minutes):\(c.motif)" }

    /// Nul tant que la saisie n'est pas envoyable.
    public static func corpsTemps(minutes: String, motif: String) -> TempsCompenseBody? {
        let t = motif.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let m = Int(minutes.trimmingCharacters(in: .whitespaces)), (1...120).contains(m), !t.isEmpty, t.count <= 400 else { return nil }
        return TempsCompenseBody(minutes: m, motif: t)
    }
}

extension LigneAppelExamen {
    func avec(statut: String?, sortieLe: String?, copieRendue: Bool) -> LigneAppelExamen {
        LigneAppelExamen(candidatId: candidatId, eleveId: eleveId, nom: nom, prenom: prenom, numeroTable: numeroTable, statut: statut,
                         arriveLe: arriveLe, sortieLe: sortieLe, copieRendue: copieRendue, mesures: mesures, retardHorsDelai: retardHorsDelai)
    }
}

public extension ApiClient {
    /// Envoie les gestes gardés, dans l'ordre. Une issue incertaine arrête l'envoi ; un refus définitif retire le geste et le dit.
    /// Au-delà d'une minute, le geste est un rejeu : le serveur le compare aux saisies faites entre-temps.
    func envoyerGestesExamen(_ journal: JournalExamen, cles: ClesIntention, maintenant: Date = Date()) async throws -> EnvoiGestesExamen {
        var envoyes = 0
        var refuses = 0
        var motif: String?
        let lecture = ISO8601DateFormatter()
        for g in journal.enAttente() {
            // Retiré entre-temps (session finie, autre geste) : il ne part pas.
            guard journal.enAttente().contains(g) else { continue }
            let rejeu: String? = lecture.date(from: g.le).map { maintenant.timeIntervalSince($0) > 60 } == true ? g.le : nil
            do {
                try await cles.executer("exa-geste:\(g.candidat):\(g.statut ?? "sortie"):\(g.abandon):\(g.le)") { (k: String) async throws -> Void in
                    if let statut = g.statut {
                        _ = try await self.envoyer("POST", "/examens/candidats/\(seg(g.candidat))/emargement",
                                                   corps: try Self.encodeur.encode(EmargementBody(statut: statut, heure: g.le, saisiAppareilLe: rejeu)), cle: k)
                    } else {
                        _ = try await self.envoyer("POST", "/examens/candidats/\(seg(g.candidat))/sortie",
                                                   corps: try Self.encodeur.encode(SortieBody(copieRendue: g.copie, abandon: g.abandon, heure: g.le, saisiAppareilLe: rejeu)), cle: k)
                    }
                }
                envoyes += 1
                journal.retirer(g)
            } catch let e as ErreurApi {
                switch e {
                case .nonAuthentifie, .appliTropAncienne: throw e
                default: break
                }
                if ClesIntention.incertaine(e) { break }
                refuses += 1
                motif = e.localizedDescription
                journal.retirer(g)
            }
        }
        return EnvoiGestesExamen(envoyes: envoyes, refuses: refuses, restants: journal.enAttente().count, motif: motif)
    }

    func banqueSujetsExamens() async throws -> [SujetBanque] { try await get("/examens/banque-sujets") }

    func lienSujetBanque(_ sujetId: String, cle: String) async throws -> LienSujet {
        try await post("/examens/banque-sujets/\(seg(sujetId))/lien", [:], cle: cle)
    }

    func mesSurveillancesExamen() async throws -> [MaSurveillance] { try await get("/examens/mes-surveillances") }
    func appelSalleExamen(_ salleEpreuveId: String) async throws -> [LigneAppelExamen] { try await get("/examens/salles/\(seg(salleEpreuveId))/appel") }

    func emargerCandidat(_ candidatId: String, statut: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/examens/candidats/\(seg(candidatId))/emargement", corps: try Self.encodeur.encode(EmargementBody(statut: statut)), cle: cle)
    }

    func sortieCandidat(_ candidatId: String, copieRendue: Bool, abandon: Bool, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/examens/candidats/\(seg(candidatId))/sortie", corps: try Self.encodeur.encode(SortieBody(copieRendue: copieRendue, abandon: abandon)), cle: cle)
    }

    func echangesSurveillance() async throws -> [EchangeOuvert] { try await get("/examens/echanges") }

    func demanderEchange(_ surveillanceId: String, demander: Bool, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/examens/surveillances/\(seg(surveillanceId))/echange", corps: try Self.encodeur.encode(EchangeBody(demander: demander)), cle: cle)
    }

    func reprendreSurveillance(_ surveillanceId: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/examens/surveillances/\(seg(surveillanceId))/reprise", corps: Data("{}".utf8), cle: cle)
    }

    func rendreTempsExamen(_ salleEpreuveId: String, _ corps: TempsCompenseBody, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/examens/salles/\(seg(salleEpreuveId))/temps-compense", corps: try Self.encodeur.encode(corps), cle: cle)
    }

    func erratasExamen() async throws -> [ErratumExamen] { try await get("/examens/mes-errata") }

    func accuserErratum(_ erratumId: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/examens/errata/\(seg(erratumId))/lu", corps: Data("{}".utf8), cle: cle)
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
