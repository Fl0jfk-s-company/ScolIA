import Foundation

// Examens, centre d'examen : la chaîne des sujets nationaux (socle 38, lot EX16, EXA-402 à 405), miroir de `ExamensCentre.kt`.
// Personnel qui a le droit `examens.session_gerer`. Le serveur décide de tout : l'ordre imposé de la chaîne (réception, ouverture
// des enveloppes, remise des copies), les deux témoins distincts, l'observation obligatoire si les scellés ne sont pas intacts.
// Chaque étape est un procès-verbal : elle ne s'enregistre qu'après un geste explicite, avec deux témoins nommés. La réception des
// listes de l'autorité, la purge et les registres restent sur le web (D-003). Rien n'est gardé hors ligne.

public struct LigneTableauBordExamens: Decodable, Equatable, Identifiable, Sendable {
    public let sessionId: String
    public let titre: String
    /// `centre_national` pour une session de centre d'examen.
    public let nature: String
    public let etat: String
    public let du: String
    public let au: String
    public let prete: Bool
    public let problemes: [String]
    public var id: String { sessionId }

    public init(sessionId: String, titre: String, nature: String = "", etat: String = "", du: String = "", au: String = "", prete: Bool = false, problemes: [String] = []) {
        self.sessionId = sessionId; self.titre = titre; self.nature = nature; self.etat = etat
        self.du = du; self.au = au; self.prete = prete; self.problemes = problemes
    }

    enum CodingKeys: String, CodingKey { case sessionId, titre, nature, etat, du, au, prete, problemes }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        sessionId = try c.decode(String.self, forKey: .sessionId)
        titre = try c.decode(String.self, forKey: .titre)
        nature = try c.decodeIfPresent(String.self, forKey: .nature) ?? ""
        etat = try c.decodeIfPresent(String.self, forKey: .etat) ?? ""
        du = try c.decodeIfPresent(String.self, forKey: .du) ?? ""
        au = try c.decodeIfPresent(String.self, forKey: .au) ?? ""
        prete = try c.decodeIfPresent(Bool.self, forKey: .prete) ?? false
        problemes = try c.decodeIfPresent([String].self, forKey: .problemes) ?? []
    }
}

public struct TableauBordExamens: Decodable, Equatable, Sendable {
    public let lignes: [LigneTableauBordExamens]

    public init(lignes: [LigneTableauBordExamens] = []) { self.lignes = lignes }

    enum CodingKeys: String, CodingKey { case lignes }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        lignes = try c.decodeIfPresent([LigneTableauBordExamens].self, forKey: .lignes) ?? []
    }
}

public struct ChaineEpreuveCentre: Decodable, Equatable, Identifiable, Sendable {
    public let epreuveId: String
    public let libelle: String
    /// Instant `AAAA-MM-JJTHH:MM:SSZ`.
    public let debut: String
    public let recuLe: String?
    public let coffre: String?
    public let ouverteLe: String?
    public let scellesIntacts: Bool?
    public let observation: String?
    public let remisLe: String?
    public let nombreCopies: Int?
    /// `a_recevoir`, `a_ouvrir`, `a_remettre`, `terminee` : calculé par le serveur.
    public let etape: String
    public var id: String { epreuveId }

    public init(epreuveId: String, libelle: String, debut: String = "", recuLe: String? = nil, coffre: String? = nil, ouverteLe: String? = nil, scellesIntacts: Bool? = nil, observation: String? = nil, remisLe: String? = nil, nombreCopies: Int? = nil, etape: String) {
        self.epreuveId = epreuveId; self.libelle = libelle; self.debut = debut; self.recuLe = recuLe; self.coffre = coffre
        self.ouverteLe = ouverteLe; self.scellesIntacts = scellesIntacts; self.observation = observation
        self.remisLe = remisLe; self.nombreCopies = nombreCopies; self.etape = etape
    }

    enum CodingKeys: String, CodingKey { case epreuveId, libelle, debut, recuLe, coffre, ouverteLe, scellesIntacts, observation, remisLe, nombreCopies, etape }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        epreuveId = try c.decode(String.self, forKey: .epreuveId)
        libelle = try c.decode(String.self, forKey: .libelle)
        debut = try c.decodeIfPresent(String.self, forKey: .debut) ?? ""
        recuLe = try c.decodeIfPresent(String.self, forKey: .recuLe)
        coffre = try c.decodeIfPresent(String.self, forKey: .coffre)
        ouverteLe = try c.decodeIfPresent(String.self, forKey: .ouverteLe)
        scellesIntacts = try c.decodeIfPresent(Bool.self, forKey: .scellesIntacts)
        observation = try c.decodeIfPresent(String.self, forKey: .observation)
        remisLe = try c.decodeIfPresent(String.self, forKey: .remisLe)
        nombreCopies = try c.decodeIfPresent(Int.self, forKey: .nombreCopies)
        etape = try c.decode(String.self, forKey: .etape)
    }
}

public struct SuiviCentreExamens: Decodable, Equatable, Sendable {
    public let sessionId: String
    public let titre: String
    public let du: String
    public let au: String
    public let candidatsExterieurs: Int
    public let surveillantsConvoques: Int
    public let purgee: Bool
    public let epreuves: [ChaineEpreuveCentre]

    enum CodingKeys: String, CodingKey { case sessionId, titre, du, au, candidatsExterieurs, surveillantsConvoques, purgee, epreuves }

    public init(sessionId: String, titre: String, du: String = "", au: String = "", candidatsExterieurs: Int = 0, surveillantsConvoques: Int = 0, purgee: Bool = false, epreuves: [ChaineEpreuveCentre] = []) {
        self.sessionId = sessionId; self.titre = titre; self.du = du; self.au = au
        self.candidatsExterieurs = candidatsExterieurs; self.surveillantsConvoques = surveillantsConvoques
        self.purgee = purgee; self.epreuves = epreuves
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        sessionId = try c.decode(String.self, forKey: .sessionId)
        titre = try c.decode(String.self, forKey: .titre)
        du = try c.decodeIfPresent(String.self, forKey: .du) ?? ""
        au = try c.decodeIfPresent(String.self, forKey: .au) ?? ""
        candidatsExterieurs = try c.decodeIfPresent(Int.self, forKey: .candidatsExterieurs) ?? 0
        surveillantsConvoques = try c.decodeIfPresent(Int.self, forKey: .surveillantsConvoques) ?? 0
        purgee = try c.decodeIfPresent(Bool.self, forKey: .purgee) ?? false
        epreuves = try c.decodeIfPresent([ChaineEpreuveCentre].self, forKey: .epreuves) ?? []
    }
}

/// Un membre du personnel proposé comme témoin (`GET /personnel/search`).
public struct TemoinPossible: Decodable, Equatable, Identifiable, Sendable {
    public let userId: String
    public let label: String
    public let role: String
    public var id: String { userId }

    enum CodingKeys: String, CodingKey { case userId, label, role }

    public init(userId: String, label: String = "", role: String = "") {
        self.userId = userId; self.label = label; self.role = role
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        userId = try c.decode(String.self, forKey: .userId)
        label = try c.decodeIfPresent(String.self, forKey: .label) ?? ""
        role = try c.decodeIfPresent(String.self, forKey: .role) ?? ""
    }
}

public struct ReceptionSujetsCorps: Encodable, Equatable, Sendable {
    public let recuLe: String
    public let coffre: String
    public let temoin1: String
    public let temoin2: String

    enum CodingKeys: String, CodingKey { case recuLe, coffre, temoin1 = "temoin_1", temoin2 = "temoin_2" }
}

public struct OuvertureEnveloppesCorps: Encodable, Equatable, Sendable {
    public let ouverteLe: String
    public let temoin1: String
    public let temoin2: String
    public let scellesIntacts: Bool
    public let observation: String?

    enum CodingKeys: String, CodingKey { case ouverteLe, temoin1 = "temoin_1", temoin2 = "temoin_2", scellesIntacts, observation }
}

public struct RemiseCopiesCorps: Encodable, Equatable, Sendable {
    public let remisLe: String
    public let nombreCopies: Int
    public let remisA: String
}

public struct CreeCentre: Decodable, Equatable, Sendable {
    public let id: String
}

public extension ApiClient {
    func tableauBordExamens() async throws -> TableauBordExamens { try await get("/examens/tableau-de-bord") }

    func suiviCentreExamens(_ sessionId: String) async throws -> SuiviCentreExamens { try await get("/examens/centre/sessions/\(seg(sessionId))/suivi") }

    func temoinsPossibles(_ recherche: String) async throws -> [TemoinPossible] { try await get("/personnel/search?q=\(q(recherche))") }

    func recevoirSujetsCentre(_ epreuveId: String, _ corps: ReceptionSujetsCorps, cle: String? = nil) async throws -> CreeCentre {
        try decoder(try await envoyer("POST", "/examens/centre/epreuves/\(seg(epreuveId))/reception", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func ouvrirEnveloppesCentre(_ epreuveId: String, _ corps: OuvertureEnveloppesCorps, cle: String? = nil) async throws -> CreeCentre {
        try decoder(try await envoyer("POST", "/examens/centre/epreuves/\(seg(epreuveId))/ouverture", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func remettreCopiesCentre(_ epreuveId: String, _ corps: RemiseCopiesCorps, cle: String? = nil) async throws -> CreeCentre {
        try decoder(try await envoyer("POST", "/examens/centre/epreuves/\(seg(epreuveId))/bordereau", corps: try Self.encodeur.encode(corps), cle: cle))
    }
}

public extension Module {
    static let examensCentre = Module(id: "examensCentre", titre: "Centre d'examen", ordre: 264, symbole: "lock.shield")
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur décide.
public enum ExamensCentre {
    public static let prefixeChemins = "/examens/centre/"
    public static let coffreMax = 80
    public static let observationMax = 300
    public static let destinataireMax = 120
    public static let copiesMax = 5000
    public static let natureCentre = "centre_national"

    public static let declaration = DeclarationModule(.examensCentre) { c in
        c.profil == .personnel && c.a("examens.session_gerer")
    }

    private static var paris: TimeZone { TimeZone(identifier: "Europe/Paris") ?? .current }

    public static func jour(_ iso: String) -> String {
        iso.count >= 10 ? "\(iso.dropFirst(8).prefix(2))/\(iso.dropFirst(5).prefix(2))/\(iso.prefix(4))" : iso
    }

    public static func sessionsCentre(_ t: TableauBordExamens) -> [LigneTableauBordExamens] {
        t.lignes.filter { $0.nature == natureCentre }.sorted { ($0.du, $0.titre) < ($1.du, $1.titre) }
    }

    public static func libelleSession(_ l: LigneTableauBordExamens) -> String { "\(l.titre) · du \(jour(l.du)) au \(jour(l.au))" }

    public static func libelleProbleme(_ code: String) -> String {
        switch code {
        case "sans_epreuve": return "Aucune épreuve"
        case "epreuve_sans_salle": return "Épreuve sans salle"
        case "salle_sans_responsable": return "Salle sans responsable"
        case "incident_ouvert": return "Incident ouvert"
        default: return code
        }
    }

    public static func libelleEtape(_ e: String) -> String {
        switch e {
        case "a_recevoir": return "Sujets à recevoir"
        case "a_ouvrir": return "Enveloppes à ouvrir"
        case "a_remettre": return "Copies à remettre"
        case "terminee": return "Chaîne terminée"
        default: return e
        }
    }

    /// Prochaine action de la chaîne, dans l'ordre imposé par le serveur ; `nil` quand elle est finie.
    public static func prochaineAction(_ e: ChaineEpreuveCentre) -> String? {
        switch e.etape {
        case "a_recevoir": return "reception"
        case "a_ouvrir": return "ouverture"
        case "a_remettre": return "bordereau"
        default: return nil
        }
    }

    public static func libelleAction(_ a: String) -> String {
        switch a {
        case "reception": return "Enregistrer la réception des sujets"
        case "ouverture": return "Enregistrer l'ouverture des enveloppes"
        case "bordereau": return "Enregistrer la remise des copies"
        default: return a
        }
    }

    private static func date(_ iso: String) -> Date? {
        let f = ISO8601DateFormatter()
        f.formatOptions = [.withInternetDateTime]
        return f.date(from: iso)
    }

    /// Heure de Paris d'un instant `…Z` : `jj/mm à HHhMM`.
    public static func quand(_ instant: String) -> String {
        guard let d = date(instant) else { return instant }
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = paris
        let p = cal.dateComponents([.day, .month, .hour, .minute], from: d)
        return String(format: "%02d/%02d à %02dh%02d", p.day ?? 0, p.month ?? 0, p.hour ?? 0, p.minute ?? 0)
    }

    /// Ce qui est déjà tracé pour une épreuve, une ligne par étape faite.
    public static func traces(_ e: ChaineEpreuveCentre) -> [String] {
        var l: [String] = []
        if let r = e.recuLe {
            var t = "Sujets reçus le \(quand(r))"
            if let c = e.coffre, !c.trimmingCharacters(in: .whitespaces).isEmpty { t += " (coffre : \(c))" }
            l.append(t)
        }
        if let o = e.ouverteLe {
            var t = "Enveloppes ouvertes le \(quand(o))"
            if e.scellesIntacts == false {
                t += " : scellés non intacts"
                if let obs = e.observation { t += " (« \(obs) »)" }
            } else {
                t += " : scellés intacts"
            }
            l.append(t)
        }
        if let r = e.remisLe {
            var t = "Copies remises le \(quand(r))"
            if let n = e.nombreCopies { t += " : \(n) copie\(n > 1 ? "s" : "")" }
            l.append(t)
        }
        return l
    }

    /// Instant UTC (`AAAA-MM-JJTHH:MM:SSZ`) d'un jour et d'une heure saisis à l'heure de Paris (`AAAA-MM-JJ`, `HH:MM`).
    /// `nil` si la saisie est invalide : le bouton reste inactif.
    public static func instant(jour: String, heure: String) -> String? {
        let j = jour.trimmingCharacters(in: .whitespaces).split(separator: "-").map(String.init)
        let h = heure.trimmingCharacters(in: .whitespaces).replacingOccurrences(of: "h", with: ":").split(separator: ":").map(String.init)
        guard j.count == 3, h.count == 2,
              j[0].count == 4, j[1].count == 2, j[2].count == 2,
              let an = Int(j[0]), let mo = Int(j[1]), let jo = Int(j[2]), let hh = Int(h[0]), let mm = Int(h[1]),
              (0...23).contains(hh), (0...59).contains(mm), h[1].count == 2 else { return nil }
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = paris
        let comp = DateComponents(timeZone: paris, year: an, month: mo, day: jo, hour: hh, minute: mm)
        guard let d = cal.date(from: comp) else { return nil }
        // Refuse un jour qui n'existe pas (30 février) : la date relue doit être celle saisie.
        let relu = cal.dateComponents([.year, .month, .day, .hour, .minute], from: d)
        guard relu.year == an, relu.month == mo, relu.day == jo, relu.hour == hh, relu.minute == mm else { return nil }
        let f = ISO8601DateFormatter()
        f.formatOptions = [.withInternetDateTime]
        f.timeZone = TimeZone(identifier: "UTC")
        return f.string(from: d)
    }

    /// Ajoute ou retire un témoin de la sélection ; deux au plus, jamais deux fois la même personne.
    public static func basculerTemoin(_ choisis: [TemoinPossible], _ t: TemoinPossible) -> [TemoinPossible] {
        if choisis.contains(where: { $0.userId == t.userId }) { return choisis.filter { $0.userId != t.userId } }
        if choisis.count >= 2 { return choisis }
        return choisis + [t]
    }

    private static func texteOk(_ t: String, _ max: Int) -> Bool {
        !t.isEmpty && t.count <= max && !t.unicodeScalars.contains { CharacterSet.controlCharacters.contains($0) }
    }

    private static func temoinsOk(_ t: [TemoinPossible]) -> Bool { t.count == 2 && t[0].userId != t[1].userId }

    public static func corpsReception(instant: String?, coffre: String, temoins: [TemoinPossible]) -> ReceptionSujetsCorps? {
        let c = coffre.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let instant, texteOk(c, coffreMax), temoinsOk(temoins) else { return nil }
        return ReceptionSujetsCorps(recuLe: instant, coffre: c, temoin1: temoins[0].userId, temoin2: temoins[1].userId)
    }

    public static func corpsOuverture(instant: String?, scellesIntacts: Bool, observation: String, temoins: [TemoinPossible]) -> OuvertureEnveloppesCorps? {
        let o = observation.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let instant, temoinsOk(temoins) else { return nil }
        if !o.isEmpty && !texteOk(o, observationMax) { return nil }
        if !scellesIntacts && o.isEmpty { return nil }
        return OuvertureEnveloppesCorps(ouverteLe: instant, temoin1: temoins[0].userId, temoin2: temoins[1].userId, scellesIntacts: scellesIntacts, observation: o.isEmpty ? nil : o)
    }

    public static func corpsBordereau(instant: String?, copies: String, remisA: String) -> RemiseCopiesCorps? {
        let a = remisA.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let instant, let n = Int(copies.trimmingCharacters(in: .whitespaces)), (0...copiesMax).contains(n), texteOk(a, destinataireMax) else { return nil }
        return RemiseCopiesCorps(remisLe: instant, nombreCopies: n, remisA: a)
    }

    /// Recherche de témoin telle que le serveur la recevra : une ligne, bornée.
    public static func recherche(_ saisie: String) -> String {
        String(String(saisie.map { $0.unicodeScalars.contains { CharacterSet.controlCharacters.contains($0) } ? " " : $0 })
            .trimmingCharacters(in: .whitespaces).prefix(100))
    }

    public static func intention(_ action: String, _ epreuveId: String) -> String { "examens-centre-\(action):\(epreuveId)" }
}
