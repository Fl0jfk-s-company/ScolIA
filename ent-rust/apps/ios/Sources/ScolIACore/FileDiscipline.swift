import Foundation

// MARK: Discipline (socle 13, lot D11) : file de traitement de la vie scolaire (DIS-128)
// Miroir de `FileDiscipline.kt`. Incidents ouverts, gravité immédiate d'abord puis du plus ancien au plus récent (ordre du
// serveur, conservé). Aucun nom d'élève ni texte de faits dans la file : numéro, lieu, gravité, compteurs. Le détail et les
// suites restent sur le web (D-003). Lecture directe.

public struct LigneFile: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let numero: String
    public let survenuLe: String
    public let lieuType: String
    public let gravite: String
    /// `declare` ou `pris_en_charge`.
    public let etat: String
    public let faitConstate: Bool
    public let prisEnChargePar: String?
    public let eleves: Int
    public let elevesSansSuite: Int
    public let rapportsAttendus: Int
    public let engagementObligatoire: Bool

    public init(id: String, numero: String, survenuLe: String, lieuType: String, gravite: String, etat: String, faitConstate: Bool = false, prisEnChargePar: String? = nil, eleves: Int = 0, elevesSansSuite: Int = 0, rapportsAttendus: Int = 0, engagementObligatoire: Bool = false) {
        self.id = id; self.numero = numero; self.survenuLe = survenuLe; self.lieuType = lieuType; self.gravite = gravite; self.etat = etat
        self.faitConstate = faitConstate; self.prisEnChargePar = prisEnChargePar; self.eleves = eleves; self.elevesSansSuite = elevesSansSuite
        self.rapportsAttendus = rapportsAttendus; self.engagementObligatoire = engagementObligatoire
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        numero = try c.decode(String.self, forKey: .numero)
        survenuLe = try c.decode(String.self, forKey: .survenuLe)
        lieuType = try c.decode(String.self, forKey: .lieuType)
        gravite = try c.decode(String.self, forKey: .gravite)
        etat = try c.decode(String.self, forKey: .etat)
        faitConstate = try c.decodeIfPresent(Bool.self, forKey: .faitConstate) ?? false
        prisEnChargePar = try c.decodeIfPresent(String.self, forKey: .prisEnChargePar)
        eleves = try c.decodeIfPresent(Int.self, forKey: .eleves) ?? 0
        elevesSansSuite = try c.decodeIfPresent(Int.self, forKey: .elevesSansSuite) ?? 0
        rapportsAttendus = try c.decodeIfPresent(Int.self, forKey: .rapportsAttendus) ?? 0
        engagementObligatoire = try c.decodeIfPresent(Bool.self, forKey: .engagementObligatoire) ?? false
    }
}

public extension Module {
    static let fileDiscipline = Module(id: "fileDiscipline", titre: "File discipline", ordre: 129, symbole: "tray.full")
}

public enum FileDiscipline {
    /// Vie scolaire et direction : `discipline.incidents.traiter`.
    public static let declaration = DeclarationModule(.fileDiscipline, priorite: 14) { c in
        c.profil == .personnel && c.a("discipline.incidents.traiter")
    }

    public static func libelleLieu(_ l: String) -> String {
        switch l {
        case "salle": return "Salle de cours"
        case "cour": return "Cour"
        case "couloir": return "Couloir"
        case "cantine": return "Restauration"
        case "internat": return "Internat"
        case "sortie": return "Sortie ou voyage"
        case "transport": return "Transport"
        case "abords": return "Abords de l'établissement"
        case "en_ligne": return "En ligne"
        case "stage": return "Stage"
        case "autre": return "Autre lieu"
        default: return l
        }
    }

    public static func libelleGravite(_ g: String) -> String {
        switch g {
        case "ordinaire": return "Ordinaire"
        case "importante": return "Importante"
        case "immediate": return "Immédiate (à signaler à la direction)"
        default: return g
        }
    }

    public static func heure(_ iso: String, fuseau: TimeZone = .current) -> String {
        let a = ISO8601DateFormatter()
        a.formatOptions = [.withInternetDateTime]
        let b = ISO8601DateFormatter()
        b.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        guard let d = a.date(from: iso) ?? b.date(from: iso) else { return iso }
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = fuseau
        let c = cal.dateComponents([.day, .month, .hour, .minute], from: d)
        return String(format: "%02d/%02d à %02d:%02d", c.day ?? 0, c.month ?? 0, c.hour ?? 0, c.minute ?? 0)
    }

    public static func titre(_ l: LigneFile) -> String { "\(l.numero) · \(libelleGravite(l.gravite))" }

    public static func detail(_ l: LigneFile) -> String {
        var s = "\(libelleLieu(l.lieuType)) · \(heure(l.survenuLe)) · \(l.eleves) élève(s)"
        if l.elevesSansSuite > 0 { s += " · \(l.elevesSansSuite) sans suite" }
        if l.rapportsAttendus > 0 { s += " · \(l.rapportsAttendus) rapport(s) attendu(s)" }
        if l.engagementObligatoire { s += " · engagement de procédure obligatoire" }
        s += l.prisEnChargePar == nil ? " · à prendre en charge" : " · pris en charge"
        return s
    }

    public static func prenable(_ l: LigneFile) -> Bool { l.prisEnChargePar == nil && l.etat == "declare" }

    public static func urgentes(_ l: [LigneFile]) -> Int { l.filter { $0.gravite == "immediate" && $0.prisEnChargePar == nil }.count }

    public static func resume(_ l: [LigneFile]) -> String {
        if l.isEmpty { return "Aucun incident à traiter." }
        let u = urgentes(l)
        return u > 0 ? "\(l.count) incident(s) ouvert(s), dont \(u) de gravité immédiate à prendre en charge." : "\(l.count) incident(s) ouvert(s)."
    }

    public static func question(_ l: LigneFile) -> String { "Prendre en charge l'incident \(l.numero) ?" }
    public static let messageCoupure = "La connexion a échoué : la prise en charge n'est peut-être pas enregistrée. Actualisez la file avant de recommencer."
    public static func intention(_ id: String) -> String { "incident-prise:\(id)" }
}

public extension ApiClient {
    func fileDiscipline() async throws -> [LigneFile] { try await get("/discipline/file") }

    func prendreEnChargeIncident(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/discipline/incidents/\(seg(id))/prise-en-charge", corps: Data("{}".utf8), cle: cle)
    }
}
