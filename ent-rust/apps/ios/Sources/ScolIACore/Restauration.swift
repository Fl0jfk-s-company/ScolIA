import Foundation

// Restauration (socle 40, lots R0 et R1 ; mobile : menus et droit au repas), miroir de `Restauration.kt`.
// Sources : `GET /menus-cantine` (menus publiés seulement pour une famille ou un élève), `GET /repas/activites`,
// `GET /eleves/{id}/repas/droits` (R1, phrase fixe par jour), dispenses de R0 (`/eleves/{id}/repas/dispenses`),
// allergènes (R5, `GET /menus-cantine/allergenes`). Le serveur décide de tout : heure limite, horizon de 92 jours, cause
// codée, jamais de motif libre. Une ligne `declare = false` se lit « non renseigné », jamais « sans allergène ». Les
// consignes alimentaires d'un enfant (santé, socle 34) ne passent PAS par là. Le filtre personnel d'une famille reste sur
// l'appareil et n'est jamais envoyé (R-RS17).

public struct ActiviteRepas: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let code: String
    public let libelle: String
    public let kind: String
    public let actif: Bool

    enum CodingKeys: String, CodingKey { case id, code, libelle, kind, actif }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        code = try c.decodeIfPresent(String.self, forKey: .code) ?? ""
        libelle = try c.decode(String.self, forKey: .libelle)
        kind = try c.decodeIfPresent(String.self, forKey: .kind) ?? ""
        actif = try c.decodeIfPresent(Bool.self, forKey: .actif) ?? true
    }
}

/// Une ligne du calendrier des droits : `statut` vaut `du`, `non_du`, `hors_droit` ou `rien`.
public struct LigneDroitRepas: Decodable, Equatable, Sendable {
    public let jour: String
    public let activiteId: String
    public let statut: String
    public let cause: String?
    public let causes: [String]
    public let explication: String

    enum CodingKeys: String, CodingKey { case jour, activiteId, statut, cause, causes, explication }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        jour = try c.decode(String.self, forKey: .jour)
        activiteId = try c.decode(String.self, forKey: .activiteId)
        statut = try c.decode(String.self, forKey: .statut)
        cause = try c.decodeIfPresent(String.self, forKey: .cause)
        causes = try c.decodeIfPresent([String].self, forKey: .causes) ?? []
        explication = try c.decodeIfPresent(String.self, forKey: .explication) ?? ""
    }
}

/// Une ligne du calendrier des repas (R4) : le serveur dit quels gestes sont encore possibles.
public struct JourRepas: Decodable, Equatable, Sendable {
    public let jour: String
    public let activiteId: String
    public let service: String
    public let statut: String
    public let explication: String
    public let peutReserver: Bool
    public let reservationId: String?
    public let peutAnnulerReservation: Bool
    public let peutPrevenir: Bool
    public let dispenseId: String?
    public let peutReprendre: Bool
    public let limite: String?
}

public struct ResultatReservation: Decodable, Equatable, Sendable {
    public let jour: String
    public let reservee: Bool
    public let motif: String?
}

/// Un plat proposé au choix (R4).
public struct PlatAuChoix: Decodable, Equatable, Sendable {
    public let id: String
    public let libelle: String
    public let vegetarien: Bool
    public init(id: String, libelle: String, vegetarien: Bool = false) { self.id = id; self.libelle = libelle; self.vegetarien = vegetarien }
}

/// `GET /eleves/{id}/repas/choix` : un jour où l'élève mange et où plusieurs plats sont proposés.
public struct ChoixDuJour: Decodable, Equatable, Sendable {
    public let jour: String
    public let activiteId: String
    public let service: String
    public let plats: [PlatAuChoix]
    public let choisi: String?
    public let defaut: String
    public let limite: String
    public let modifiable: Bool
}

public struct ChoisirPlatBody: Encodable, Equatable, Sendable {
    public let activiteId: String
    public let jour: String
    public let platId: String
    public init(activiteId: String, jour: String, platId: String) { self.activiteId = activiteId; self.jour = jour; self.platId = platId }
}

public struct ReserverRepasBody: Encodable, Equatable, Sendable {
    public let activiteId: String
    public let jours: [String]
    public init(activiteId: String, jours: [String]) { self.activiteId = activiteId; self.jours = jours }
}

public struct DispenseRepas: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let eleveId: String
    public let activiteId: String
    public let activiteLabel: String?
    public let jour: String
    public let cause: String
    public let causeLibelle: String
    public let source: String
    public let annulee: Bool

    enum CodingKeys: String, CodingKey { case id, eleveId, activiteId, activiteLabel, jour, cause, causeLibelle, source, annulee }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        eleveId = try c.decode(String.self, forKey: .eleveId)
        activiteId = try c.decode(String.self, forKey: .activiteId)
        activiteLabel = try c.decodeIfPresent(String.self, forKey: .activiteLabel)
        jour = try c.decode(String.self, forKey: .jour)
        cause = try c.decodeIfPresent(String.self, forKey: .cause) ?? "autre"
        causeLibelle = try c.decodeIfPresent(String.self, forKey: .causeLibelle) ?? ""
        source = try c.decodeIfPresent(String.self, forKey: .source) ?? ""
        annulee = try c.decodeIfPresent(Bool.self, forKey: .annulee) ?? false
    }
}

public struct PoserDispenseBody: Encodable, Equatable, Sendable {
    public let activiteId: String
    public let jour: String
    public let cause: String
    public init(activiteId: String, jour: String, cause: String) { self.activiteId = activiteId; self.jour = jour; self.cause = cause }
}

/// Une ligne du menu et ses allergènes : `declare == false` veut dire « non renseigné ».
public struct AllergenesLigne: Decodable, Equatable, Sendable {
    /// `entree`, `plat` ou `dessert`.
    public let ligne: String
    public let declare: Bool
    public let presents: [String]
    public let traces: [String]

    enum CodingKeys: String, CodingKey { case ligne, declare, presents, traces }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        ligne = try c.decode(String.self, forKey: .ligne)
        declare = try c.decodeIfPresent(Bool.self, forKey: .declare) ?? false
        presents = try c.decodeIfPresent([String].self, forKey: .presents) ?? []
        traces = try c.decodeIfPresent([String].self, forKey: .traces) ?? []
    }

    public init(ligne: String, declare: Bool = false, presents: [String] = [], traces: [String] = []) {
        self.ligne = ligne; self.declare = declare; self.presents = presents; self.traces = traces
    }
}

/// `GET /menus-cantine/allergenes` : un élément par menu de la période.
public struct AllergenesMenu: Decodable, Equatable, Sendable {
    public let menuId: String
    public let jour: String
    public let publie: Bool
    public let lignes: [AllergenesLigne]

    enum CodingKeys: String, CodingKey { case menuId, jour, publie, lignes }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        menuId = try c.decode(String.self, forKey: .menuId)
        jour = try c.decode(String.self, forKey: .jour)
        publie = try c.decodeIfPresent(Bool.self, forKey: .publie) ?? false
        lignes = try c.decodeIfPresent([AllergenesLigne].self, forKey: .lignes) ?? []
    }

    public init(menuId: String, jour: String, publie: Bool = true, lignes: [AllergenesLigne] = []) {
        self.menuId = menuId; self.jour = jour; self.publie = publie; self.lignes = lignes
    }
}

/// RES-122 : jours de repas d'un élève pour un service (lundi à dimanche) et demande de changement en attente.
public struct JoursRepasEleve: Codable, Sendable, Equatable {
    public struct Demande: Codable, Sendable, Equatable {
        public let id: String
        public let jours: [Bool]
        public let aPartirDe: String
    }
    public let activiteId: String
    public let service: String
    public let ouverts: [Bool]
    public let jours: [Bool]
    public let demande: Demande?
}

public struct DemandeJoursBody: Encodable, Sendable {
    public let activiteId: String
    public let jours: [Bool]
    public let aPartirDe: String
    public init(activiteId: String, jours: [Bool], aPartirDe: String) {
        self.activiteId = activiteId; self.jours = jours; self.aPartirDe = aPartirDe
    }
}

public extension ApiClient {
    func joursRepas(_ eleveId: String) async throws -> [JoursRepasEleve] { try await get("/eleves/\(seg(eleveId))/repas/jours") }

    func demanderJoursRepas(_ eleveId: String, _ corps: DemandeJoursBody, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/eleves/\(seg(eleveId))/repas/jours", corps: try Self.encodeur.encode(corps), cle: cle)
    }

    func allergenesMenus(debut: String, fin: String) async throws -> [AllergenesMenu] {
        try await get("/menus-cantine/allergenes?debut=\(q(debut))&fin=\(q(fin))")
    }

    func activitesRepas() async throws -> [ActiviteRepas] { try await get("/repas/activites") }

    func droitsRepas(_ eleveId: String, du: String, au: String) async throws -> [LigneDroitRepas] {
        try await get("/eleves/\(seg(eleveId))/repas/droits?du=\(q(du))&au=\(q(au))")
    }

    func calendrierRepas(_ eleveId: String, du: String, au: String) async throws -> [JourRepas] {
        try await get("/eleves/\(seg(eleveId))/repas/calendrier?du=\(q(du))&au=\(q(au))")
    }

    func reserverRepas(_ eleveId: String, _ corps: ReserverRepasBody, cle: String? = nil) async throws -> [ResultatReservation] {
        try decoder(try await envoyer("POST", "/eleves/\(seg(eleveId))/repas/reservations", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func choixRepas(_ eleveId: String, du: String, au: String) async throws -> [ChoixDuJour] {
        try await get("/eleves/\(seg(eleveId))/repas/choix?du=\(q(du))&au=\(q(au))")
    }

    func choisirPlatRepas(_ eleveId: String, _ corps: ChoisirPlatBody, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/eleves/\(seg(eleveId))/repas/choix", corps: try Self.encodeur.encode(corps), cle: cle)
    }

    func annulerReservationRepas(_ eleveId: String, _ reservationId: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/eleves/\(seg(eleveId))/repas/reservations/\(seg(reservationId))/annuler", corps: Data("{}".utf8), cle: cle)
    }

    func dispensesRepas(_ eleveId: String) async throws -> [DispenseRepas] { try await get("/eleves/\(seg(eleveId))/repas/dispenses") }

    func poserDispenseRepas(_ eleveId: String, _ corps: PoserDispenseBody, cle: String? = nil) async throws -> DispenseRepas {
        try decoder(try await envoyer("POST", "/eleves/\(seg(eleveId))/repas/dispenses", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func annulerDispenseRepas(_ eleveId: String, _ dispenseId: String, cle: String? = nil) async throws -> DispenseRepas {
        try decoder(try await envoyer("POST", "/eleves/\(seg(eleveId))/repas/dispenses/\(seg(dispenseId))/annuler", corps: Data("{}".utf8), cle: cle))
    }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur valide.
public extension Module {
    static let repas = Module(id: "repas", titre: "Repas", ordre: 186, symbole: "fork.knife")
}

public enum Restauration {
    /// Menus de la semaine avec allergènes, droit au repas de l'élève et dispenses (élève, ou enfant pour une famille).
    public static let declaration = DeclarationModule(.repas) { c in c.profil == .eleve || c.profil == .famille }

    /// Les 14 allergènes de l'annexe II du règlement (UE) 1169/2011, par code du serveur.
    public static let allergenes = ["gluten", "crustaces", "oeufs", "poissons", "arachides", "soja", "lait", "fruits_a_coque",
                                    "celeri", "moutarde", "sesame", "sulfites", "lupin", "mollusques"]

    public static func libelleAllergene(_ c: String) -> String {
        switch c {
        case "gluten": return "Gluten"
        case "crustaces": return "Crustacés"
        case "oeufs": return "Œufs"
        case "poissons": return "Poissons"
        case "arachides": return "Arachides"
        case "soja": return "Soja"
        case "lait": return "Lait"
        case "fruits_a_coque": return "Fruits à coque"
        case "celeri": return "Céleri"
        case "moutarde": return "Moutarde"
        case "sesame": return "Sésame"
        case "sulfites": return "Sulfites"
        case "lupin": return "Lupin"
        case "mollusques": return "Mollusques"
        default: return c
        }
    }

    public static func libelleLigne(_ l: String) -> String {
        switch l {
        case "entree": return "Entrée"
        case "plat": return "Plat"
        case "dessert": return "Dessert"
        default: return l
        }
    }

    /// Texte d'une ligne : « non renseigné » n'est jamais lu comme « sans allergène ».
    public static func texteAllergenes(_ l: AllergenesLigne) -> String {
        if !l.declare { return "Allergènes non renseignés" }
        if l.presents.isEmpty && l.traces.isEmpty { return "Aucun allergène déclaré" }
        var p: [String] = []
        if !l.presents.isEmpty { p.append("Contient : " + l.presents.map(libelleAllergene).joined(separator: ", ")) }
        if !l.traces.isEmpty { p.append("Traces possibles : " + l.traces.map(libelleAllergene).joined(separator: ", ")) }
        return p.joined(separator: " · ")
    }

    /// Allergènes du menu d'un jour (menu publié seulement).
    public static func allergenesDuJour(_ l: [AllergenesMenu], _ jour: Date) -> AllergenesMenu? {
        let j = iso(jour)
        return l.first { $0.jour.prefix(10) == j && $0.publie }
    }

    /// Lignes à signaler pour le filtre personnel : une ligne qui contient ou peut contenir un allergène filtré, et une
    /// ligne non renseignée quand un filtre est actif (on ne peut pas affirmer qu'elle convient).
    public static func lignesASignaler(_ m: AllergenesMenu, filtre: Set<String>) -> [AllergenesLigne] {
        if filtre.isEmpty { return [] }
        return m.lignes.filter { !$0.declare || !Set($0.presents + $0.traces).isDisjoint(with: filtre) }
    }

    /// Le filtre ne garde que des codes connus ; il se range en une chaîne locale, triée.
    public static func filtreVersTexte(_ f: Set<String>) -> String { f.filter(allergenes.contains).sorted().joined(separator: ",") }

    public static func filtreDepuisTexte(_ t: String?) -> Set<String> {
        Set((t ?? "").split(separator: ",").map(String.init).filter(allergenes.contains))
    }

    /// Causes que la famille peut annoncer ; les autres (sortie, voyage, stage) viennent des socles sources.
    public static let causesFamille = ["absence_annoncee", "panier_fourni", "rendez_vous", "autre"]

    public static func libelleCause(_ c: String) -> String {
        switch c {
        case "absence_annoncee": return "Absence annoncée"
        case "panier_fourni", "panier_famille": return "Repas fourni par la famille"
        case "rendez_vous": return "Rendez-vous"
        case "sortie_scolaire": return "Sortie scolaire"
        case "voyage": return "Voyage"
        case "stage": return "Stage"
        case "autre": return "Autre cause"
        default: return c
        }
    }

    public static func libelleStatut(_ s: String) -> String {
        switch s {
        case "du": return "Repas prévu"
        case "non_du": return "Pas de repas"
        case "hors_droit": return "Hors droit"
        case "rien": return "Aucun droit"
        default: return s
        }
    }

    private static var calendrier: Calendar {
        var c = Calendar(identifier: .iso8601)
        c.timeZone = TimeZone(identifier: "Europe/Paris")!
        return c
    }

    /// `2026-12-07` (jour de Paris).
    public static func iso(_ d: Date) -> String {
        let c = calendrier.dateComponents([.year, .month, .day], from: d)
        return String(format: "%04d-%02d-%02d", c.year!, c.month!, c.day!)
    }

    public static func date(_ iso: String) -> Date? {
        let p = iso.prefix(10).split(separator: "-").compactMap { Int($0) }
        guard p.count == 3 else { return nil }
        return calendrier.date(from: DateComponents(year: p[0], month: p[1], day: p[2], hour: 12))
    }

    /// Lundi de la semaine de `jour`.
    public static func lundi(_ jour: Date) -> Date {
        let c = calendrier
        let debut = c.dateComponents([.yearForWeekOfYear, .weekOfYear], from: jour)
        return c.date(from: debut).flatMap { c.date(byAdding: .hour, value: 12, to: c.startOfDay(for: $0)) } ?? jour
    }

    public static func ajouterJours(_ d: Date, _ n: Int) -> Date { calendrier.date(byAdding: .day, value: n, to: d) ?? d }

    /// Du lundi au vendredi.
    public static func joursOuvres(_ lundi: Date) -> [Date] { (0..<5).map { ajouterJours(lundi, $0) } }

    private static let jours = ["lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche"]

    public static func libelleJour(_ d: Date) -> String {
        let c = calendrier.dateComponents([.weekday, .day, .month], from: d)
        let i = ((c.weekday! + 5) % 7)
        return String(format: "%@ %02d/%02d", jours[i], c.day!, c.month!)
    }

    /// Menu publié du jour ; un brouillon n'est jamais montré.
    public static func menuDuJour(_ menus: [MenuCantine], _ jour: Date) -> MenuCantine? {
        let j = iso(jour)
        return menus.first { $0.jour.prefix(10) == j && $0.publie }
    }

    public static func lignes(_ m: MenuCantine) -> [(String, String)] {
        [("Entrée", m.entree), ("Plat", m.plat), ("Dessert", m.dessert)].filter { !$0.1.trimmingCharacters(in: .whitespaces).isEmpty }
    }

    /// `nil` : recevable.
    public static func intentionReservation(_ eleveId: String, _ c: ReserverRepasBody) -> String {
        "repas-reserve:\(eleveId)\u{1F}\(c.activiteId)\u{1F}\(c.jours.joined(separator: ","))"
    }

    public static func choixDe(_ l: [ChoixDuJour], activiteId: String, jour: String) -> ChoixDuJour? {
        l.first { $0.activiteId == activiteId && $0.jour.prefix(10) == jour.prefix(10) }
    }

    /// Plat servi : celui choisi, sinon celui par défaut.
    public static func libellePlat(_ p: PlatAuChoix, _ c: ChoixDuJour) -> String {
        var t = p.id == (c.choisi ?? c.defaut) ? "✓ " : ""
        t += p.libelle
        if p.vegetarien { t += " (végétarien)" }
        if c.choisi == nil && p.id == c.defaut { t += " — par défaut" }
        return t
    }

    public static func intentionChoix(_ eleveId: String, _ c: ChoisirPlatBody) -> String {
        "repas-plat:\(eleveId)\u{1F}\(c.activiteId)\u{1F}\(c.jour)\u{1F}\(c.platId)"
    }

    public static func intentionAnnulationReservation(_ eleveId: String, _ id: String) -> String { "repas-reservation-annule:\(eleveId)\u{1F}\(id)" }

    /// « 2026-09-03T18:00:00 » devient « Possible jusqu'au jeudi 03/09 à 18 h 00 ».
    public static func libelleLimite(_ limite: String) -> String {
        let jour = date(String(limite.prefix(10))).map(libelleJour) ?? String(limite.prefix(10))
        let heure = limite.dropFirst(11)
        return "Possible jusqu'au \(jour) à \(Int(heure.prefix(2)) ?? 0) h \(heure.dropFirst(3).prefix(2))"
    }

    /// Ce qui n'a pas été réservé, avec le motif du serveur ; `nil` quand tout est passé.
    public static func refusReservation(_ r: [ResultatReservation]) -> String? {
        let t = r.filter { !$0.reservee }
            .map { "\(date($0.jour).map(libelleJour) ?? $0.jour) : \($0.motif ?? "")" }
            .joined(separator: " ; ")
        return t.isEmpty ? nil : t
    }

    public static func erreurDispense(_ cause: String) -> String? { causesFamille.contains(cause) ? nil : "Cause inconnue." }

    public static func corpsDispense(_ activiteId: String, _ jour: String, _ cause: String) -> PoserDispenseBody {
        PoserDispenseBody(activiteId: activiteId, jour: String(jour.prefix(10)), cause: cause)
    }

    public static func intentionDispense(_ eleveId: String, _ c: PoserDispenseBody) -> String {
        "repas-dispense:\(eleveId)\u{1F}\(c.activiteId)\u{1F}\(c.jour)\u{1F}\(c.cause)"
    }

    public static func intentionAnnulation(_ eleveId: String, _ dispenseId: String) -> String { "repas-annule:\(eleveId)\u{1F}\(dispenseId)" }

    /// Dispense à montrer : non annulée, du jour courant ou à venir, la plus proche d'abord.
    public static func dispensesAVenir(_ l: [DispenseRepas], aujourdhui: Date) -> [DispenseRepas] {
        let j = iso(aujourdhui)
        return l.filter { !$0.annulee && String($0.jour.prefix(10)) >= j }.sorted { $0.jour < $1.jour }
    }

    /// Dispense déjà posée pour ce jour et ce service (un jour ne se pose qu'une fois).
    public static func dispenseDuJour(_ l: [DispenseRepas], activiteId: String, jour: String) -> DispenseRepas? {
        l.first { !$0.annulee && $0.activiteId == activiteId && $0.jour.prefix(10) == jour.prefix(10) }
    }
}
