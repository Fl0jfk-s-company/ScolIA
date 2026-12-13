import Foundation

// Menus de la cantine, côté famille et élève (socle 40 : restauration), miroir de `Cantine.kt`.
// Source : `ent-api/src/dto.rs` (`MenuCantineDto`), `GET /menus-cantine?debut=&fin=`. **Lecture seule** : la saisie et la
// publication des menus sont réservées à l'intendance (web). Le serveur ne rend à une famille ou à un élève que les menus
// publiés ; le client filtre quand même. Aucune règle métier ici.

/// Le menu d'un jour (`jour` = date ISO `2026-12-14`).
public struct MenuCantine: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let jour: String
    public let entree: String
    public let plat: String
    public let dessert: String
    public let notes: String
    public let publie: Bool
    public init(id: String, jour: String, entree: String = "", plat: String = "", dessert: String = "", notes: String = "", publie: Bool = true) {
        self.id = id; self.jour = jour; self.entree = entree; self.plat = plat; self.dessert = dessert; self.notes = notes; self.publie = publie
    }
    enum CodingKeys: String, CodingKey { case id, jour, entree, plat, dessert, notes, publie }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        jour = try c.decode(String.self, forKey: .jour)
        entree = try c.decodeIfPresent(String.self, forKey: .entree) ?? ""
        plat = try c.decodeIfPresent(String.self, forKey: .plat) ?? ""
        dessert = try c.decodeIfPresent(String.self, forKey: .dessert) ?? ""
        notes = try c.decodeIfPresent(String.self, forKey: .notes) ?? ""
        publie = try c.decodeIfPresent(Bool.self, forKey: .publie) ?? true
    }
}

/// Logique d'écran pure (testée hors iOS). Dates en français sans dépendre de la langue de l'appareil.
public enum Cantine {
    public static let prefixeChemins = "/menus-cantine"

    public static let mention = "Les menus sont publiés par l'établissement et peuvent changer ; seuls les menus publiés sont affichés."

    private static let jours = ["Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi", "Dimanche"]
    private static let mois = [
        "janvier", "février", "mars", "avril", "mai", "juin",
        "juillet", "août", "septembre", "octobre", "novembre", "décembre",
    ]

    private static var calendrierUTC: Calendar {
        var c = Calendar(identifier: .gregorian)
        c.timeZone = TimeZone(identifier: "UTC")!
        return c
    }

    private struct Jour { let annee: Int; let mois: Int; let jour: Int }

    private static func lire(_ iso: String) -> Jour? {
        let p = iso.prefix(10).split(separator: "-")
        guard p.count == 3, let a = Int(p[0]), let m = Int(p[1]), let j = Int(p[2]),
              (1...12).contains(m), (1...31).contains(j) else { return nil }
        let c = DateComponents(year: a, month: m, day: j)
        guard let d = calendrierUTC.date(from: c), calendrierUTC.dateComponents([.year, .month, .day], from: d) == c else { return nil }
        return Jour(annee: a, mois: m, jour: j)
    }

    private static func date(_ j: Jour) -> Date {
        calendrierUTC.date(from: DateComponents(year: j.annee, month: j.mois, day: j.jour))!
    }

    private static func iso(_ d: Date) -> String {
        let c = calendrierUTC.dateComponents([.year, .month, .day], from: d)
        return String(format: "%04d-%02d-%02d", c.year!, c.month!, c.day!)
    }

    private static func plus(_ d: Date, jours n: Int) -> Date { calendrierUTC.date(byAdding: .day, value: n, to: d)! }

    /// Jour courant à Paris (`2026-12-14`).
    public static func aujourdhui(_ maintenant: Date = Date()) -> String {
        var c = Calendar(identifier: .gregorian)
        c.timeZone = TimeZone(identifier: "Europe/Paris")!
        let p = c.dateComponents([.year, .month, .day], from: maintenant)
        return String(format: "%04d-%02d-%02d", p.year!, p.month!, p.day!)
    }

    /// Chemin de lecture d'une période (bornes incluses).
    public static func chemin(debut: String, fin: String) -> String { "\(prefixeChemins)?debut=\(debut)&fin=\(fin)" }

    /// Bornes ISO (lundi, dimanche) de la semaine de `jour`, décalée de `decalage` semaines.
    public static func semaine(_ jour: String, decalage: Int = 0) -> (debut: String, fin: String) {
        guard let j = lire(jour) else { return (jour, jour) }
        let d = date(j)
        let weekday = calendrierUTC.component(.weekday, from: d) // 1 = dimanche
        let lundi = plus(d, jours: -((weekday + 5) % 7) + 7 * decalage)
        return (iso(lundi), iso(plus(lundi, jours: 6)))
    }

    /// « Lundi 14 décembre » ; la chaîne d'origine si elle est illisible.
    public static func libelleJour(_ s: String) -> String {
        guard let j = lire(s) else { return s }
        let weekday = calendrierUTC.component(.weekday, from: date(j))
        return "\(jours[(weekday + 5) % 7]) \(j.jour) \(mois[j.mois - 1])"
    }

    /// « Semaine du 14 au 20 décembre » ou « Semaine du 28 décembre au 3 janvier ».
    public static func libelleSemaine(_ debut: String) -> String {
        guard let d = lire(debut), let f = lire(semaine(debut).fin) else { return debut }
        if d.mois == f.mois { return "Semaine du \(d.jour) au \(f.jour) \(mois[f.mois - 1])" }
        return "Semaine du \(d.jour) \(mois[d.mois - 1]) au \(f.jour) \(mois[f.mois - 1])"
    }

    /// Menus publiés, par jour croissant (un seul menu par jour : le dernier reçu l'emporte).
    public static func publies(_ l: [MenuCantine]) -> [MenuCantine] {
        var parJour: [String: MenuCantine] = [:]
        for m in l where m.publie { parJour[String(m.jour.prefix(10))] = m }
        return parJour.values.sorted { $0.jour.prefix(10) < $1.jour.prefix(10) }
    }

    /// Lignes courtes d'un menu (les parties vides sont omises).
    public static func lignes(_ m: MenuCantine) -> [String] {
        func net(_ s: String) -> String { s.trimmingCharacters(in: .whitespacesAndNewlines) }
        var r: [String] = []
        if !net(m.entree).isEmpty { r.append("Entrée : \(net(m.entree))") }
        if !net(m.plat).isEmpty { r.append("Plat : \(net(m.plat))") }
        if !net(m.dessert).isEmpty { r.append("Dessert : \(net(m.dessert))") }
        if !net(m.notes).isEmpty { r.append(net(m.notes)) }
        return r
    }
}

public extension ApiClient {
    /// `GET /menus-cantine?debut=&fin=` : les menus de la période.
    func menusCantine(debut: String, fin: String) async throws -> [MenuCantine] { try await get(Cantine.chemin(debut: debut, fin: fin)) }
}

// MARK: - Module (registre)

extension Module {
    /// Menus de la cantine (socle 40) : la semaine, jour par jour ; lecture, pour les élèves et les familles.
    public static let cantine = Module(id: "cantine", titre: "Menus de la cantine", ordre: 201, symbole: "fork.knife")
}

extension DeclarationModule {
    public static let cantine = DeclarationModule(.cantine) { $0.profil == .famille || $0.profil == .eleve }
}
