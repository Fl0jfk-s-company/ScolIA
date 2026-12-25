import Foundation

// Mon colloscope, côté étudiant de CPGE (socle 51, lot PBA4 mobile), miroir de `MonColloscope.kt`. Source :
// `ent-api/src/postbac.rs` (`GET /postbac/cpge/mon-colloscope`) et `ent-db/src/postbac_pba4.rs` (`cpge_mon_colloscope`). L'étudiant voit
// les colles de SON trinôme dans le colloscope **publié**, ses camarades de trinôme, SA note et son appréciation (jamais celles des
// autres) et ses crédits de l'année. Lecture seule, aucun cache hors ligne ; le serveur juge tout.

public struct MaColle: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let trinomeNumero: Int
    public let matiereLibelle: String?
    public let colleurLibelle: String?
    public let creneauDebut: String
    public let dureeMinutes: Int
    public let salleLibelle: String?
    /// `prevue`, `faite`, `reportee` ou `annulee`.
    public let etat: String
    public let motifReport: String?
    public let absent: Bool?
    public let note: Double?
    public let appreciation: String?
    public init(id: String, trinomeNumero: Int, matiereLibelle: String? = nil, colleurLibelle: String? = nil, creneauDebut: String, dureeMinutes: Int,
                salleLibelle: String? = nil, etat: String, motifReport: String? = nil, absent: Bool? = nil, note: Double? = nil, appreciation: String? = nil) {
        self.id = id; self.trinomeNumero = trinomeNumero; self.matiereLibelle = matiereLibelle; self.colleurLibelle = colleurLibelle
        self.creneauDebut = creneauDebut; self.dureeMinutes = dureeMinutes; self.salleLibelle = salleLibelle; self.etat = etat
        self.motifReport = motifReport; self.absent = absent; self.note = note; self.appreciation = appreciation
    }
}

public struct MonColloscopeReponse: Decodable, Equatable, Sendable {
    public let colles: [MaColle]
    public let camarades: [String]
    public let credits: Int?
    public init(colles: [MaColle] = [], camarades: [String] = [], credits: Int? = nil) {
        self.colles = colles; self.camarades = camarades; self.credits = credits
    }
}

/// Une journée du colloscope : son libellé (« Mercredi 10 mars ») et ses colles dans l'ordre.
public struct JourColloscope: Equatable, Identifiable, Sendable {
    public let jour: String
    public let libelle: String
    public let colles: [MaColle]
    public var id: String { jour }
}

public enum MonColloscope {
    public static let creditsAnnuels = 60

    private static func formatJour(_ format: String) -> DateFormatter {
        let f = DateFormatter()
        f.locale = Locale(identifier: format == "yyyy-MM-dd" ? "en_US_POSIX" : "fr_FR")
        f.timeZone = TimeZone(identifier: "Europe/Paris")
        f.dateFormat = format
        return f
    }

    /// Jour de Paris de la colle, « AAAA-MM-JJ » ; la chaîne d'origine si elle est illisible.
    public static func jourDe(_ c: MaColle) -> String {
        guard let d = ColleCpge.instant(c.creneauDebut) else { return c.creneauDebut }
        return formatJour("yyyy-MM-dd").string(from: d)
    }

    public static func heure(_ iso: String) -> String { ColleCpge.heure(iso) }

    /// Colles regroupées par jour de Paris, jours et colles dans l'ordre chronologique (ordre stable à égalité).
    public static func parJour(_ l: [MaColle]) -> [JourColloscope] {
        let triees = l.enumerated().sorted { a, b in
            let da = ColleCpge.instant(a.element.creneauDebut) ?? Date(timeIntervalSince1970: 0)
            let db = ColleCpge.instant(b.element.creneauDebut) ?? Date(timeIntervalSince1970: 0)
            return da != db ? da < db : a.offset < b.offset
        }.map(\.element)
        var jours: [String] = []
        var groupes: [String: [MaColle]] = [:]
        for c in triees {
            let j = jourDe(c)
            if groupes[j] == nil { jours.append(j) }
            groupes[j, default: []].append(c)
        }
        return jours.map { JourColloscope(jour: $0, libelle: libelleJour($0), colles: groupes[$0] ?? []) }
    }

    /// « Mercredi 10 mars » ; le texte d'origine s'il est illisible.
    public static func libelleJour(_ jour: String) -> String {
        guard let d = formatJour("yyyy-MM-dd").date(from: jour) else { return jour }
        let t = formatJour("EEEE d MMMM").string(from: d)
        return t.prefix(1).uppercased() + t.dropFirst()
    }

    /// La prochaine colle à venir (prévue, à partir de `maintenant`), ou `nil`.
    public static func prochaine(_ l: [MaColle], maintenant: Date) -> MaColle? {
        l.filter { $0.etat == "prevue" && (ColleCpge.instant($0.creneauDebut).map { $0 >= maintenant } ?? false) }
            .min { (ColleCpge.instant($0.creneauDebut) ?? .distantFuture) < (ColleCpge.instant($1.creneauDebut) ?? .distantFuture) }
    }

    public static func titre(_ c: MaColle) -> String {
        let nom = c.matiereLibelle.flatMap { $0.trimmingCharacters(in: .whitespaces).isEmpty ? nil : $0 } ?? "Colle"
        return "\(nom) · \(heure(c.creneauDebut))"
    }

    /// « 1 h · avec M. Durand · salle B12 » : seules les informations connues.
    public static func detail(_ c: MaColle) -> String {
        var p = [Examens.duree(c.dureeMinutes)]
        if let n = c.colleurLibelle, !n.trimmingCharacters(in: .whitespaces).isEmpty { p.append("avec \(n)") }
        if let s = c.salleLibelle, !s.trimmingCharacters(in: .whitespaces).isEmpty { p.append("salle \(s)") }
        return p.joined(separator: " · ")
    }

    public static func libelleEtat(_ e: String) -> String {
        switch e {
        case "prevue": return "À venir"
        case "faite": return "Faite"
        case "reportee": return "Reportée"
        case "annulee": return "Annulée"
        default: return e
        }
    }

    /// « 14,5/20 », « Absent », « Pas encore notée » (colle faite sans note) ou « » (colle pas encore passée, reportée, annulée).
    public static func libelleNote(_ c: MaColle) -> String {
        if c.etat != "faite" { return "" }
        if c.absent == true { return "Absent" }
        guard let n = c.note else { return "Pas encore notée" }
        return ColleCpge.libelleNote(NoteColle(eleveId: "", version: 1, absent: false, note: n))
    }

    /// Le motif du report, seulement pour une colle reportée.
    public static func motif(_ c: MaColle) -> String? {
        guard c.etat == "reportee", let m = c.motifReport, !m.trimmingCharacters(in: .whitespaces).isEmpty else { return nil }
        return m
    }

    public static func libelleCredits(_ credits: Int?) -> String {
        guard let credits else { return "Crédits : pas encore attribués" }
        return "Crédits : \(credits) sur \(creditsAnnuels)"
    }

    public static func trinome(_ r: MonColloscopeReponse) -> String {
        guard let n = r.colles.first?.trinomeNumero else { return "" }
        return "Trinôme \(n)" + (r.camarades.isEmpty ? "" : " avec " + r.camarades.joined(separator: ", "))
    }
}

public extension ApiClient {
    /// `GET /postbac/cpge/mon-colloscope` : les colles du trinôme à partir de `depuis` (« AAAA-MM-JJ » ; 14 jours avant aujourd'hui par défaut côté serveur).
    func monColloscope(depuis: String? = nil) async throws -> MonColloscopeReponse {
        try await get(depuis.map { "/postbac/cpge/mon-colloscope?depuis=\(q($0))" } ?? "/postbac/cpge/mon-colloscope")
    }
}

// MARK: - Module (registre)

extension Module {
    /// « Mon colloscope » (socle 51, PBA4) : l'étudiant de CPGE voit ses colles, sa note et ses crédits.
    public static let monColloscope = Module(id: "mon_colloscope", titre: "Mon colloscope", ordre: 191, symbole: "calendar.badge.clock")
}

extension MonColloscope {
    /// Visible de l'étudiant (profil élève) ; le serveur renvoie un colloscope vide à un compte sans trinôme.
    public static let declaration = DeclarationModule(.monColloscope) { $0.profil == .eleve }
}
