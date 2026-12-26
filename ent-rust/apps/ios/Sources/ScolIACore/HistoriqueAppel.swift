import Foundation

// Historique d'une ligne d'appel (`GET /appels/{id}/lignes/{eleve}/historique`) et incohérences d'un appel
// (`GET /appels/{id}/incoherences`), miroir de `HistoriqueAppel.kt`. Lecture seule ; le serveur décide qui voit quoi. Jamais gardé hors ligne.

public struct LigneHistoriqueAppel: Decodable, Equatable, Sendable {
    public let version: Int
    public let etatAvant: String?
    public let etatApres: String
    public let minutes: Int?
    public let canal: String
    public let motifCode: String?
    public let motifTexte: String?
    public let creeLe: String

    enum CodingKeys: String, CodingKey { case version, etatAvant, etatApres, minutes, canal, motifCode, motifTexte, creeLe }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        version = try c.decode(Int.self, forKey: .version)
        etatAvant = try c.decodeIfPresent(String.self, forKey: .etatAvant)
        etatApres = try c.decode(String.self, forKey: .etatApres)
        minutes = try c.decodeIfPresent(Int.self, forKey: .minutes)
        canal = try c.decodeIfPresent(String.self, forKey: .canal) ?? ""
        motifCode = try c.decodeIfPresent(String.self, forKey: .motifCode)
        motifTexte = try c.decodeIfPresent(String.self, forKey: .motifTexte)
        creeLe = try c.decodeIfPresent(String.self, forKey: .creeLe) ?? ""
    }

    public init(version: Int, etatAvant: String? = nil, etatApres: String, minutes: Int? = nil, canal: String = "",
                motifCode: String? = nil, motifTexte: String? = nil, creeLe: String = "") {
        self.version = version; self.etatAvant = etatAvant; self.etatApres = etatApres; self.minutes = minutes
        self.canal = canal; self.motifCode = motifCode; self.motifTexte = motifTexte; self.creeLe = creeLe
    }
}

public struct IncoherenceLigneAppel: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { "\(eleveId)/\(code)" }
    public let eleveId: String
    public let code: String
}

public extension ApiClient {
    func historiqueLigneAppel(_ appelId: String, _ eleveId: String) async throws -> [LigneHistoriqueAppel] {
        try await get("/appels/\(seg(appelId))/lignes/\(seg(eleveId))/historique")
    }

    func incoherencesAppel(_ appelId: String) async throws -> [IncoherenceLigneAppel] {
        try await get("/appels/\(seg(appelId))/incoherences")
    }
}

public enum HistoriqueAppel {
    public static let aucun = "Aucun changement enregistré pour cet élève."
    public static let aucuneIncoherence = "Aucune incohérence détectée."

    static func etat(_ code: String?) -> String {
        switch code {
        case nil: return "—"
        case "present": return "Présent"
        case "absent": return "Absent"
        case "retard": return "En retard"
        case "non_pointe": return "Non pointé"
        case "localise": return "Localisé"
        case "attendu_ailleurs": return "Attendu ailleurs"
        case "present_dispense": return "Présent, dispensé"
        default: return code ?? "—"
        }
    }

    public static func libelleCanal(_ c: String) -> String {
        switch c {
        case "web": return "web"
        case "mobile": return "appli"
        case "hors_ligne": return "appli, hors ligne"
        case "systeme": return "système"
        default: return c
        }
    }

    public static func libelleMotif(_ code: String?, _ texte: String?) -> String? {
        let base: String?
        switch code {
        case nil: base = nil
        case "saisie": base = "Saisie"
        case "situation": base = "Situation connue"
        case "validation": base = "Validation de l'appel"
        case "neutralisation": base = "Appel neutralisé"
        case "correction_vie_scolaire": base = "Correction de la vie scolaire"
        case "exclusion_cours": base = "Exclusion du cours"
        case "arrivee_vie_scolaire": base = "Arrivée à la vie scolaire"
        case "erreur_saisie": base = "Erreur de saisie"
        case "billet_entree": base = "Billet d'entrée à la vie scolaire"
        case "oubli": base = "Oubli"
        default: base = code
        }
        let t = texte?.trimmingCharacters(in: .whitespaces)
        let s = [base, (t?.isEmpty ?? true) ? nil : t].compactMap { $0 }.joined(separator: " : ")
        return s.isEmpty ? nil : s
    }

    /// « 10/12/2026 à 10:42 », heure de Paris de l'instant UTC envoyé par le serveur ; un format inattendu est rendu tel quel.
    public static func quand(_ iso: String) -> String {
        guard let d = ColleCpge.instant(iso) else { return iso }
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = TimeZone(identifier: "Europe/Paris")
        f.dateFormat = "dd/MM/yyyy 'à' HH:mm"
        return f.string(from: d)
    }

    public static func titre(_ l: LigneHistoriqueAppel) -> String {
        let m = l.minutes.map { " (\($0) min)" } ?? ""
        return l.etatAvant == nil ? etat(l.etatApres) + m : "\(etat(l.etatAvant)) → \(etat(l.etatApres))" + m
    }

    public static func detail(_ l: LigneHistoriqueAppel) -> String {
        [quand(l.creeLe), libelleCanal(l.canal), libelleMotif(l.motifCode, l.motifTexte)]
            .compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " · ")
    }

    /// Plus récent d'abord.
    public static func trier(_ l: [LigneHistoriqueAppel]) -> [LigneHistoriqueAppel] { l.sorted { $0.version > $1.version } }

    public static func libelleIncoherence(_ code: String) -> String {
        switch code {
        case "present_malgre_declaration": return "Marqué présent alors qu'une absence a été déclarée"
        case "present_alors_quen_sortie": return "Marqué présent alors qu'il est en sortie"
        case "absent_puis_present": return "Absent puis présent sur la même journée"
        case "exclusion_sans_arrivee": return "Exclu sans heure d'arrivée"
        default: return code
        }
    }
}
