import Foundation

// MARK: Discipline (socle 13, lot D11) : appel de retenue du surveillant (DIS-144, DIS-154)
// Miroir de `RetenuesAed.kt`. La liste du surveillant ne porte ni motif ni donneur (R-DS5). Le serveur décide qui voit quelle
// séance et refuse un pointage hors séance. Une absence à une retenue n'est pas une absence d'assiduité. Lecture directe.

public struct SeanceRetenue: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let jour: String
    public let heureDebut: String
    public let heureFin: String
    public let lieu: String?
    public let capacite: Int
    public let affectes: Int
    /// `planifiee`, `tenue` ou `annulee`.
    public let etat: String
    public init(id: String, jour: String, heureDebut: String, heureFin: String, lieu: String? = nil, capacite: Int = 0, affectes: Int = 0, etat: String) {
        self.id = id; self.jour = jour; self.heureDebut = heureDebut; self.heureFin = heureFin; self.lieu = lieu
        self.capacite = capacite; self.affectes = affectes; self.etat = etat
    }
}

public struct LigneRetenue: Codable, Equatable, Identifiable, Sendable {
    public let affectationId: String
    public let punitionId: String
    public let eleveId: String
    public let eleveNom: String
    public let classe: String?
    public let travail: String?
    public let dureeMinutes: Int?
    /// Déjà pointée : `present`, `retard`, `absent` ou `excuse`.
    public let presence: String?
    public let travailRendu: Bool?
    public var id: String { affectationId }
    public init(affectationId: String, punitionId: String, eleveId: String, eleveNom: String, classe: String? = nil, travail: String? = nil, dureeMinutes: Int? = nil, presence: String? = nil, travailRendu: Bool? = nil) {
        self.affectationId = affectationId; self.punitionId = punitionId; self.eleveId = eleveId; self.eleveNom = eleveNom
        self.classe = classe; self.travail = travail; self.dureeMinutes = dureeMinutes; self.presence = presence; self.travailRendu = travailRendu
    }
}

public struct ListeRetenue: Codable, Equatable, Sendable {
    public let seance: SeanceRetenue
    public let lignes: [LigneRetenue]
    public init(seance: SeanceRetenue, lignes: [LigneRetenue] = []) { self.seance = seance; self.lignes = lignes }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        seance = try c.decode(SeanceRetenue.self, forKey: .seance)
        lignes = try c.decodeIfPresent([LigneRetenue].self, forKey: .lignes) ?? []
    }
}

public struct PointageRetenue: Codable, Equatable, Sendable {
    public let punitionId: String
    public let presence: String
    public let travailRendu: Bool?
    public init(punitionId: String, presence: String, travailRendu: Bool? = nil) {
        self.punitionId = punitionId; self.presence = presence; self.travailRendu = travailRendu
    }
}

public struct PointerRetenueBody: Codable, Equatable, Sendable {
    public let lignes: [PointageRetenue]
    public init(lignes: [PointageRetenue]) { self.lignes = lignes }
}

public extension Module {
    static let retenuesAed = Module(id: "retenuesAed", titre: "Retenues", ordre: 126, symbole: "clock.badge.checkmark")
}

public enum RetenuesAed {
    /// Vie scolaire (`discipline.retenues.gerer`) ou donneur de punitions ; un surveillant désigné voit ses séances (jugé par le serveur).
    public static let declaration = DeclarationModule(.retenuesAed, priorite: 14) { c in
        c.profil == .personnel && (c.a("discipline.retenues.gerer") || c.a("punitions.donner"))
    }

    public static let presences = ["present", "retard", "absent", "excuse"]
    /// Jours à charger : aujourd'hui et les 6 suivants (le serveur plafonne la période à 31 jours).
    public static let jours = 7

    public static func libellePresence(_ p: String) -> String {
        switch p {
        case "present": return "Présent"
        case "retard": return "En retard"
        case "absent": return "Absent"
        case "excuse": return "Excusé"
        default: return p
        }
    }

    public static func libelleEtat(_ e: String) -> String {
        switch e {
        case "planifiee": return "Planifiée"
        case "tenue": return "Tenue"
        case "annulee": return "Annulée"
        default: return e
        }
    }

    /// `HH:MM:SS` du serveur → `HH:MM`.
    public static func hm(_ h: String) -> String { String(h.prefix(5)) }

    public static func titre(_ s: SeanceRetenue) -> String {
        "\(s.jour) · \(hm(s.heureDebut))–\(hm(s.heureFin))" + (s.lieu.map { " · \($0)" } ?? "")
    }

    public static func detailSeance(_ s: SeanceRetenue) -> String { "\(libelleEtat(s.etat)) · \(s.affectes) élève(s) sur \(s.capacite)" }

    /// Les séances à venir ou tenues par ordre chronologique ; les annulées en dernier.
    public static func ordonner(_ l: [SeanceRetenue]) -> [SeanceRetenue] {
        l.sorted {
            let a = ($0.etat == "annulee" ? 1 : 0, $0.jour, $0.heureDebut, $0.id)
            let b = ($1.etat == "annulee" ? 1 : 0, $1.jour, $1.heureDebut, $1.id)
            return a < b
        }
    }

    /// Séance sur laquelle on peut pointer : planifiée seulement (le serveur juge le reste).
    public static func pointable(_ s: SeanceRetenue) -> Bool { s.etat == "planifiee" }

    /// Pointage à envoyer : seulement les élèves choisis, un travail rendu n'a de sens que pour un élève venu.
    public static func corps(choix: [String: String], travail: [String: Bool]) -> PointerRetenueBody? {
        let lignes = choix.filter { presences.contains($0.value) }
            .sorted { $0.key < $1.key }
            .map { PointageRetenue(punitionId: $0.key, presence: $0.value, travailRendu: ($0.value == "present" || $0.value == "retard") ? travail[$0.key] : nil) }
        return lignes.isEmpty ? nil : PointerRetenueBody(lignes: lignes)
    }

    /// Élèves de la liste sans pointage (ni déjà enregistré ni choisi à l'écran).
    public static func restants(_ l: ListeRetenue, choix: [String: String]) -> [LigneRetenue] {
        l.lignes.filter { $0.presence == nil && choix[$0.punitionId] == nil }
    }

    public static func questionPointer(_ n: Int) -> String { n == 1 ? "Enregistrer l'appel de 1 élève ?" : "Enregistrer l'appel de \(n) élèves ?" }
    public static let questionClore = "Clore la séance ? Tous les élèves sont pointés ; la séance ne sera plus modifiable."
    public static let infoClore = "Pointez et enregistrez tous les élèves avant de clore la séance."

    /// La clôture exige que tous les élèves soient déjà pointés (enregistrés), pas seulement choisis à l'écran.
    public static func peutClore(_ l: ListeRetenue) -> Bool { l.lignes.allSatisfy { $0.presence != nil } }

    /// Le pointage est définitif : un élève déjà pointé n'offre plus de choix.
    public static func choisissable(_ l: LigneRetenue) -> Bool { l.presence == nil }
    public static let messageCoupure = "La connexion a échoué : l'appel n'est peut-être pas enregistré. Rouvrez la séance pour voir ce qui est pointé avant de recommencer."
    public static let infoAbsence = "Une absence à une retenue n'est pas une absence d'assiduité : la vie scolaire décide de la suite."

    public static func intentionPointer(_ id: String, _ b: PointerRetenueBody) -> String {
        "retenue-pointer:\(id):" + b.lignes.map { "\($0.punitionId)=\($0.presence)/\($0.travailRendu.map(String.init) ?? "null")" }.joined(separator: ",")
    }
    public static func intentionClore(_ id: String) -> String { "retenue-clore:\(id)" }
}

public extension ApiClient {
    func seancesRetenue(du: String, au: String) async throws -> [SeanceRetenue] {
        try await get("/discipline/retenues/seances?du=\(q(du))&au=\(q(au))")
    }

    func listeRetenue(_ id: String) async throws -> ListeRetenue { try await get("/discipline/retenues/seances/\(seg(id))") }

    func pointerRetenue(_ id: String, _ corps: PointerRetenueBody, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/discipline/retenues/seances/\(seg(id))/pointer", corps: try Self.encodeur.encode(corps), cle: cle)
    }

    func clorePointageRetenue(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/discipline/retenues/seances/\(seg(id))/clore", corps: Data("{}".utf8), cle: cle)
    }
}

// MARK: Appel de retenue hors ligne (miroir de `JournalRetenue`)

/// Résultat d'un envoi : envoyés, déjà enregistrés autrement (non réécrits), abandonnés (élève retiré, séance close).
public struct BilanRetenue: Equatable, Sendable {
    public let envoyes: Int
    public let dejaPointes: Int
    public let abandonnes: Int
    public init(envoyes: Int, dejaPointes: Int, abandonnes: Int) {
        self.envoyes = envoyes; self.dejaPointes = dejaPointes; self.abandonnes = abandonnes
    }
}

/// Pointages de retenue pris sans réseau (identifiants de punition et présence, aucun nom). La persistance chiffrée est
/// celle de l'application, effacée à minuit et à la fin de session.
public struct JournalRetenue: Sendable {
    private var seances: [String: [PointageRetenue]] = [:]
    public init() {}

    public mutating func noter(_ seanceId: String, _ corps: PointerRetenueBody) {
        var l = seances[seanceId] ?? []
        for p in corps.lignes {
            l.removeAll { $0.punitionId == p.punitionId }
            l.append(p)
        }
        seances[seanceId] = l
    }

    public func enAttente(_ seanceId: String) -> [PointageRetenue] { seances[seanceId] ?? [] }
    public func seancesEnAttente() -> [String] { seances.keys.sorted() }
    public func nbEnAttente() -> Int { seances.values.reduce(0) { $0 + $1.count } }
    public mutating func toutEffacer() { seances = [:] }
    public func exporter() throws -> Data { try JSONEncoder().encode(seances) }
    public mutating func importer(_ data: Data) throws { seances = try JSONDecoder().decode([String: [PointageRetenue]].self, from: data) }

    /// Ce qu'il reste à envoyer après relecture de la séance : un pointage est définitif, rien n'est réécrit et un envoi
    /// dont la réponse s'est perdue n'est pas compté deux fois.
    public func aEnvoyer(_ liste: ListeRetenue) -> PointerRetenueBody? {
        guard RetenuesAed.pointable(liste.seance) else { return nil }
        let l = enAttente(liste.seance.id).filter { p in liste.lignes.contains { $0.punitionId == p.punitionId && $0.presence == nil } }
        return l.isEmpty ? nil : PointerRetenueBody(lignes: l)
    }

    /// Retire du journal les pointages traités (`traites` = ceux présents avant l'envoi) et dit ce qu'ils sont devenus.
    public mutating func solder(_ liste: ListeRetenue, traites: [PointageRetenue], envoye: PointerRetenueBody?) -> BilanRetenue {
        let presences = Dictionary(liste.lignes.compactMap { l in l.presence.map { (l.punitionId, $0) } }, uniquingKeysWith: { a, _ in a })
        let autrement = traites.filter { presences[$0.punitionId] != nil && presences[$0.punitionId] != $0.presence }.count
        let pareil = traites.filter { presences[$0.punitionId] == $0.presence }.count
        let envoyes = envoye?.lignes.count ?? 0
        let ids = Set(traites.map(\.punitionId))
        let reste = enAttente(liste.seance.id).filter { !ids.contains($0.punitionId) }
        seances[liste.seance.id] = reste.isEmpty ? nil : reste
        return BilanRetenue(envoyes: envoyes, dejaPointes: autrement, abandonnes: traites.count - envoyes - autrement - pareil)
    }

    public static let garde = "Pas de réseau : le pointage est gardé sur le téléphone (jusqu'à minuit), à envoyer au retour du réseau."

    public static func libelleEnAttente(_ n: Int) -> String {
        n == 1 ? "1 pointage de retenue non envoyé." : "\(n) pointages de retenue non envoyés."
    }

    public static func libelleBilan(_ b: BilanRetenue) -> String {
        var r = [b.envoyes == 1 ? "1 pointage envoyé" : "\(b.envoyes) pointages envoyés"]
        if b.dejaPointes > 0 { r.append("\(b.dejaPointes) déjà pointé(s) autrement, non réécrit(s) : voyez la vie scolaire") }
        if b.abandonnes > 0 { r.append("\(b.abandonnes) abandonné(s) (élève retiré ou séance close) : prévenez la vie scolaire") }
        return r.joined(separator: ", ") + "."
    }
}
