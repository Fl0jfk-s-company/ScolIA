import Foundation

// Colles du jour, côté colleur de CPGE (socle 51, lot PBA4 mobile), miroir de `ColleCpge.kt`. Sources : `ent-api/src/postbac.rs`
// (`GET /postbac/cpge/colles`, `GET /postbac/cpge/colles/{id}/membres`, `GET|POST /postbac/cpge/colles/{id}/notes`). Le colleur voit
// SES colles du jour (la coordination les voit toutes : le serveur filtre) et note chaque élève du trinôme ; le serveur juge (une
// note est comprise entre 0 et 20, un absent n'a pas de note, chaque saisie est une version). Aucun cache hors ligne. Le report
// d'une colle reste sur le web.

public struct ColleDuJour: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let trinomeId: String
    public let matiereId: String
    public let matiereLibelle: String?
    public let creneauDebut: String
    public let dureeMinutes: Int
    public let salleId: String?
    public let etat: String
    public init(id: String, trinomeId: String, matiereId: String, matiereLibelle: String? = nil, creneauDebut: String, dureeMinutes: Int, salleId: String? = nil, etat: String) {
        self.id = id; self.trinomeId = trinomeId; self.matiereId = matiereId; self.matiereLibelle = matiereLibelle; self.creneauDebut = creneauDebut
        self.dureeMinutes = dureeMinutes; self.salleId = salleId; self.etat = etat
    }
}

public struct MembreColle: Decodable, Equatable, Identifiable, Sendable {
    public let eleveId: String
    public let libelle: String
    public var id: String { eleveId }
    enum CodingKeys: String, CodingKey { case eleveId = "id", libelle }
    public init(eleveId: String, libelle: String) { self.eleveId = eleveId; self.libelle = libelle }
}

public struct NoteColle: Decodable, Equatable, Sendable {
    public let eleveId: String
    public let version: Int
    public let absent: Bool
    public let note: Double?
    public let appreciation: String?
    public init(eleveId: String, version: Int, absent: Bool = false, note: Double? = nil, appreciation: String? = nil) {
        self.eleveId = eleveId; self.version = version; self.absent = absent; self.note = note; self.appreciation = appreciation
    }
}

public struct NoteColleBody: Encodable, Equatable, Sendable {
    public let eleveId: String
    public let note: Double?
    public let absent: Bool
    public let appreciation: String?
}

public enum ColleCpge {
    public static let appreciationMax = 600

    static func instant(_ iso: String) -> Date? {
        let f = ISO8601DateFormatter()
        f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        if let d = f.date(from: iso) { return d }
        let g = ISO8601DateFormatter()
        g.formatOptions = [.withInternetDateTime]
        return g.date(from: iso)
    }

    /// Instant UTC → « 08:30 » (heure de Paris) ; la chaîne d'origine si elle est illisible.
    public static func heure(_ iso: String) -> String {
        guard let d = instant(iso) else { return iso }
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = TimeZone(identifier: "Europe/Paris")
        f.dateFormat = "HH:mm"
        return f.string(from: d)
    }

    static var paris: Calendar {
        var c = Calendar(identifier: .gregorian)
        c.timeZone = TimeZone(identifier: "Europe/Paris")!
        return c
    }

    private static func jourFormat() -> DateFormatter {
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = TimeZone(identifier: "Europe/Paris")
        f.dateFormat = "yyyy-MM-dd"
        return f
    }

    /// Jour de Paris d'aujourd'hui, « AAAA-MM-JJ ».
    public static func aujourdhui(_ maintenant: Date = Date()) -> String { jourFormat().string(from: maintenant) }

    /// Jour décalé de `delta` jours (« AAAA-MM-JJ ») ; le jour d'origine s'il est illisible.
    public static func decaler(_ jour: String, _ delta: Int) -> String {
        let f = jourFormat()
        guard let d = f.date(from: jour), let n = paris.date(byAdding: .day, value: delta, to: d) else { return jour }
        return f.string(from: n)
    }

    /// « Aujourd'hui », « Hier », « Demain » ou « Lundi 10 mars ».
    public static func libelleJour(_ jour: String, aujourdhui: String) -> String {
        if jour == aujourdhui { return "Aujourd'hui" }
        if jour == decaler(aujourdhui, -1) { return "Hier" }
        if jour == decaler(aujourdhui, 1) { return "Demain" }
        return MonColloscope.libelleJour(jour)
    }

    /// Dans l'ordre de la journée (ordre stable à égalité).
    public static func ordonner(_ l: [ColleDuJour]) -> [ColleDuJour] {
        l.enumerated().sorted { a, b in
            let da = instant(a.element.creneauDebut) ?? Date(timeIntervalSince1970: 0)
            let db = instant(b.element.creneauDebut) ?? Date(timeIntervalSince1970: 0)
            return da != db ? da < db : a.offset < b.offset
        }.map(\.element)
    }

    public static func titre(_ c: ColleDuJour) -> String {
        let nom = c.matiereLibelle.flatMap { $0.trimmingCharacters(in: .whitespaces).isEmpty ? nil : $0 } ?? "Colle"
        return "\(nom) · \(heure(c.creneauDebut))"
    }

    public static func detail(_ c: ColleDuJour) -> String { "\(Examens.duree(c.dureeMinutes)) · \(libelleEtat(c.etat))" }

    public static func libelleEtat(_ e: String) -> String {
        switch e {
        case "prevue": return "À faire"
        case "faite": return "Faite"
        default: return e
        }
    }

    /// « 14,5/20 », « Absent », ou « Pas encore noté ».
    public static func libelleNote(_ n: NoteColle?) -> String {
        guard let n else { return "Pas encore noté" }
        if n.absent { return "Absent" }
        guard let v = n.note else { return "Pas encore noté" }
        let texte = v.truncatingRemainder(dividingBy: 1) == 0 ? String(Int(v)) : String(format: "%.1f", v).replacingOccurrences(of: ".", with: ",")
        return "\(texte)/20"
    }

    /// Dernière version de chaque élève (le serveur peut rendre l'historique).
    public static func noteCourante(_ eleveId: String, _ l: [NoteColle]) -> NoteColle? {
        l.filter { $0.eleveId == eleveId }.max { $0.version < $1.version }
    }

    /// Lit une note saisie au clavier français ou anglais (« 14,5 »). `nil` si illisible.
    public static func lireNote(_ texte: String) -> Double? {
        Double(texte.trimmingCharacters(in: .whitespaces).replacingOccurrences(of: ",", with: "."))
    }

    /// Message d'erreur de saisie, ou `nil` si la saisie est acceptable (le serveur recontrôle tout).
    public static func erreurSaisie(_ texte: String, absent: Bool, appreciation: String) -> String? {
        if appreciation.trimmingCharacters(in: .whitespacesAndNewlines).count > appreciationMax { return "L'appréciation est trop longue." }
        if absent { return nil }
        if texte.trimmingCharacters(in: .whitespaces).isEmpty { return "Saisis une note ou marque l'élève absent." }
        guard let n = lireNote(texte) else { return "La note doit être un nombre." }
        if n < 0 || n > 20 { return "La note est comprise entre 0 et 20." }
        return nil
    }

    public static func corps(eleveId: String, texte: String, absent: Bool, appreciation: String) -> NoteColleBody {
        let a = appreciation.trimmingCharacters(in: .whitespacesAndNewlines)
        return NoteColleBody(eleveId: eleveId, note: absent ? nil : lireNote(texte), absent: absent, appreciation: a.isEmpty ? nil : a)
    }
}

public extension ApiClient {
    /// `GET /postbac/cpge/colles` : les colles du jour (jour de Paris par défaut côté serveur ; `jour` = « AAAA-MM-JJ » pour un autre jour).
    func mesCollesDuJour(jour: String? = nil) async throws -> [ColleDuJour] {
        try await get(jour.map { "/postbac/cpge/colles?jour=\(q($0))" } ?? "/postbac/cpge/colles")
    }
    func membresColle(_ colleId: String) async throws -> [MembreColle] { try await get("/postbac/cpge/colles/\(seg(colleId))/membres") }
    func notesColle(_ colleId: String) async throws -> [NoteColle] { try await get("/postbac/cpge/colles/\(seg(colleId))/notes") }

    /// Rend le numéro de version créé.
    func noterColle(_ colleId: String, _ corps: NoteColleBody, cle: String? = nil) async throws -> Int {
        try decoder(try await envoyer("POST", "/postbac/cpge/colles/\(seg(colleId))/notes", corps: try Self.encodeur.encode(corps), cle: cle))
    }
}

// MARK: - Module (registre)

extension Module {
    /// « Mes colles » (socle 51, PBA4) : le colleur de CPGE voit ses colles du jour et note chaque élève.
    public static let colles = Module(id: "colles", titre: "Mes colles", ordre: 243, symbole: "pencil.and.list.clipboard")
}

extension DeclarationModule {
    public static let colles = DeclarationModule(.colles) {
        $0.profil == .personnel && ($0.aEtablissement("cpge.colles") || $0.aEtablissement("postbac.cpge"))
    }
}
