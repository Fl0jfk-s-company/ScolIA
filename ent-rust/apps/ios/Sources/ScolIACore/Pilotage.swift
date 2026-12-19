import Foundation

// « Pilotage » (socle 47, lots PI1 à PI4), miroir de `Pilotage.kt` : le tableau de bord de la direction et des adjoints, en
// lecture seule : une période (mois en cours, aujourd'hui, année scolaire), les tuiles du profil, leurs valeurs et la comparaison
// à la même période de l'an dernier. Routes `GET /referentiel/annees-statut`, `POST /pilotage/periodes` (ouvre ou retrouve,
// idempotent), `GET /pilotage/tableau?profil=&periode_id=`, `GET /pilotage/comparaison?code=&periode_id=`.
// Le serveur décide de tout (droits, seuil k, masquage secondaire). Une cellule masquée n'a aucun nombre dans la réponse :
// l'appli affiche « — » et la raison, jamais un zéro ni un écart chiffré. Aucune donnée de personne. Rien hors ligne.

public struct AnneePilotage: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let libelle: String
    public let dateDebut: String
    public let dateFin: String
    public let courante: Bool?
    public init(id: String, libelle: String, dateDebut: String, dateFin: String, courante: Bool? = false) {
        self.id = id; self.libelle = libelle; self.dateDebut = dateDebut; self.dateFin = dateFin; self.courante = courante
    }
}

public struct PeriodePilotage: Decodable, Equatable, Sendable {
    public let id: String
    public init(id: String) { self.id = id }
}

struct OuvrirPeriodeCorps: Encodable {
    let anneeId: String
    let nature: String
    let debut: String
    let fin: String
}

public struct ValeurPilotage: Decodable, Equatable, Sendable {
    public let modaliteLibelle: String?
    /// `publiable`, `masque_primaire`, `masque_secondaire`, `sans_objet` ou `incomplet`.
    public let diffusion: String
    public let numerateur: Double?
    public let denominateur: Double?
    public let effectifBase: Int?
    public let taux: String?
    public let calculeLe: String?
    public init(modaliteLibelle: String? = nil, diffusion: String, numerateur: Double? = nil, denominateur: Double? = nil, effectifBase: Int? = nil, taux: String? = nil, calculeLe: String? = "") {
        self.modaliteLibelle = modaliteLibelle; self.diffusion = diffusion; self.numerateur = numerateur
        self.denominateur = denominateur; self.effectifBase = effectifBase; self.taux = taux; self.calculeLe = calculeLe
    }
}

public struct TuilePilotage: Decodable, Equatable, Sendable, Identifiable {
    public let code: String
    public let libelle: String
    public let largeur: Int?
    public let epinglee: Bool?
    /// `nil` : indisponible (masqué, absent ou pas encore calculé), jamais un zéro.
    public let valeurs: [ValeurPilotage]?
    public var id: String { code }
    public init(code: String, libelle: String, largeur: Int? = 1, epinglee: Bool? = false, valeurs: [ValeurPilotage]? = nil) {
        self.code = code; self.libelle = libelle; self.largeur = largeur; self.epinglee = epinglee; self.valeurs = valeurs
    }
}

public struct TableauPilotage: Decodable, Equatable, Sendable {
    public let profil: String
    public let periodeId: String
    public let tuiles: [TuilePilotage]?
    public init(profil: String, periodeId: String, tuiles: [TuilePilotage]? = []) { self.profil = profil; self.periodeId = periodeId; self.tuiles = tuiles }
}

public struct ComparaisonPilotage: Decodable, Equatable, Sendable {
    public let code: String
    public let actuelle: [ValeurPilotage]?
    /// `nil` : la période équivalente de l'an dernier n'a pas été calculée (jamais un zéro inventé).
    public let periodePrecedenteId: String?
    public let precedente: [ValeurPilotage]?
    public init(code: String, actuelle: [ValeurPilotage]? = [], periodePrecedenteId: String? = nil, precedente: [ValeurPilotage]? = []) {
        self.code = code; self.actuelle = actuelle; self.periodePrecedenteId = periodePrecedenteId; self.precedente = precedente
    }
}

public extension Module {
    static let pilotage = Module(id: "pilotage", titre: "Pilotage", ordre: 136, symbole: "chart.bar")
}

public extension ApiClient {
    /// Les années scolaires de l'établissement (droit de lecture du référentiel, jugé par le serveur).
    func anneesPilotage() async throws -> [AnneePilotage] { try await get(Pilotage.cheminAnnees) }

    /// Ouvre ou retrouve une période (idempotent ; droit `pilotage.parametrer`).
    func ouvrirPeriodePilotage(_ annee: AnneePilotage, nature: String, debut: String, fin: String, cle: String? = nil) async throws -> PeriodePilotage {
        let corps = OuvrirPeriodeCorps(anneeId: annee.id, nature: nature, debut: debut, fin: fin)
        return try decoder(try await envoyer("POST", Pilotage.cheminPeriodes, corps: try Self.encodeur.encode(corps), cle: cle))
    }

    /// Le tableau de bord d'un profil pour une période : les tuiles et leurs valeurs diffusables.
    func tableauPilotage(_ profil: String, _ periode: String) async throws -> TableauPilotage { try await get(Pilotage.cheminTableau(profil, periode)) }

    /// Une valeur comparée à la même période de l'an dernier.
    func comparaisonPilotage(_ code: String, _ periode: String) async throws -> ComparaisonPilotage { try await get(Pilotage.cheminComparaison(code, periode)) }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle de diffusion : le serveur masque, l'appli n'affiche que ce qu'il rend.
public enum Pilotage {
    public static let declaration = DeclarationModule(.pilotage) { $0.profil == .personnel && $0.a("pilotage.lire") }

    public static let cheminAnnees = "/referentiel/annees-statut"
    public static let cheminPeriodes = "/pilotage/periodes"

    /// Natures de période proposées (jamais un intervalle libre) : code serveur et libellé.
    public static let natures: [(code: String, libelle: String)] = [("mois", "Mois en cours"), ("jour", "Aujourd'hui"), ("annee", "Année scolaire")]

    /// Profils de tableau (identifiants du serveur) et libellés.
    public static let profils: [(code: String, libelle: String)] = [
        ("direction", "Direction"), ("adjoint", "Adjoint"), ("cpe", "Vie scolaire"),
        ("secretariat", "Secrétariat"), ("gestion", "Gestion"), ("inclusion", "Inclusion"),
    ]

    public static let aucuneAnnee = "Aucune année scolaire courante : le pilotage n'est pas disponible."
    public static let horsAnnee = "Cette période n'est pas dans l'année scolaire courante."
    public static let tableauVide = "Aucune tuile pour ce profil : le modèle ne contient pas encore d'indicateur disponible."
    public static let nonDisponible = "Non disponible : masqué, absent ou pas encore calculé."
    public static let nonCalculee = "Non calculée"
    public static let mention =
        "Des chiffres agrégés, jamais des personnes. Une valeur calculée sur trop peu d'élèves n'est pas diffusée : elle apparaît masquée (—), jamais à zéro. Le paramétrage et le recalcul se font sur le web."

    public static func cheminTableau(_ profil: String, _ periode: String) -> String { "/pilotage/tableau?profil=\(q(profil))&periode_id=\(q(periode))" }

    public static func cheminComparaison(_ code: String, _ periode: String) -> String { "/pilotage/comparaison?code=\(q(code))&periode_id=\(q(periode))" }

    /// L'année scolaire courante, ou à défaut la plus récente par date de début.
    public static func anneeCourante(_ l: [AnneePilotage]) -> AnneePilotage? {
        l.first { $0.courante == true } ?? l.max { $0.dateDebut < $1.dateDebut }
    }

    private static func bissextile(_ a: Int) -> Bool { (a % 4 == 0 && a % 100 != 0) || a % 400 == 0 }

    private static func joursDuMois(_ a: Int, _ m: Int) -> Int {
        switch m {
        case 2: return bissextile(a) ? 29 : 28
        case 4, 6, 9, 11: return 30
        default: return 31
        }
    }

    private static func deux(_ n: Int) -> String { n < 10 ? "0\(n)" : "\(n)" }

    private static func lire(_ iso: String) -> (a: Int, m: Int, j: Int)? {
        let p = iso.prefix(10).split(separator: "-", omittingEmptySubsequences: false)
        guard p.count == 3, let a = Int(p[0]), let m = Int(p[1]), let j = Int(p[2]), (1...12).contains(m), (1...joursDuMois(a, m)).contains(j) else { return nil }
        return (a, m, j)
    }

    /// Bornes (début, fin) : l'année scolaire entière, le mois civil entier de `jour`, ou ce seul `jour`. `nil` si la nature est inconnue,
    /// le jour illisible ou hors de l'année (le serveur revérifie).
    public static func bornes(_ nature: String, _ annee: AnneePilotage, _ jour: String) -> (debut: String, fin: String)? {
        guard let d = lire(jour) else { return nil }
        let j = String(jour.prefix(10))
        let debut = String(annee.dateDebut.prefix(10)), fin = String(annee.dateFin.prefix(10))
        if nature != "annee" && (j < debut || j > fin) { return nil }
        switch nature {
        case "annee": return (debut, fin)
        case "jour": return (j, j)
        case "mois": return ("\(d.a)-\(deux(d.m))-01", "\(d.a)-\(deux(d.m))-\(deux(joursDuMois(d.a, d.m)))")
        default: return nil
        }
    }

    public static func libelleDiffusion(_ d: String) -> String {
        switch d {
        case "publiable": return "Publié"
        case "masque_primaire": return "Masqué : effectif trop faible pour être diffusé"
        case "masque_secondaire": return "Masqué : protège une autre cellule masquée"
        case "incomplet": return "Source incomplète : valeur non diffusée"
        default: return "Sans objet"
        }
    }

    private static func nombre(_ x: Double) -> String {
        if abs(x - x.rounded()) < 1e-9 { return String(Int(x.rounded())) }
        return String(format: "%.1f", locale: Locale(identifier: "en_US_POSIX"), x).replacingOccurrences(of: ".", with: ",")
    }

    /// « ≈ 12 % » (taux du serveur), sinon « 12 » ou « 12 sur 80 » ; « — » et la raison pour une cellule non publiée.
    public static func phrase(_ v: ValeurPilotage) -> String {
        if v.diffusion != "publiable" { return "— (\(libelleDiffusion(v.diffusion)))" }
        if let t = v.taux { return t + (v.effectifBase.map { " (sur \($0))" } ?? "") }
        if let n = v.numerateur { return nombre(n) + (v.denominateur.map { " sur \(nombre($0))" } ?? "") }
        return "—"
    }

    /// Ligne de valeur : « Seconde : ≈ 12 % » ou seulement la phrase pour une valeur sans modalité.
    public static func ligne(_ v: ValeurPilotage) -> String {
        if let m = v.modaliteLibelle, !m.trimmingCharacters(in: .whitespaces).isEmpty { return "\(m) : \(phrase(v))" }
        return phrase(v)
    }

    /// « Calculé le 18/12/2026 » ; vide si la date est illisible.
    public static func calculeLe(_ v: ValeurPilotage) -> String {
        guard let d = lire(v.calculeLe ?? "") else { return "" }
        return "Calculé le \(deux(d.j))/\(deux(d.m))/\(d.a)"
    }

    /// Les tuiles à valeurs d'abord ; l'ordre du modèle (celui du serveur) est conservé, seules les indisponibles passent après (tri stable).
    public static func trier(_ l: [TuilePilotage]) -> [TuilePilotage] {
        l.filter { $0.valeurs != nil } + l.filter { $0.valeurs == nil }
    }

    /// Comparaison à l'an dernier ; jamais d'écart chiffré (il révélerait une cellule masquée).
    public static func lignesComparaison(_ c: ComparaisonPilotage) -> [String] {
        var l = ["Cette période :"]
        let actuelle = c.actuelle ?? []
        l += actuelle.isEmpty ? [nonDisponible] : actuelle.map(ligne)
        l.append("Même période l'an dernier :")
        let precedente = c.precedente ?? []
        if c.periodePrecedenteId == nil { l.append(nonCalculee) } else { l += precedente.isEmpty ? [nonDisponible] : precedente.map(ligne) }
        return l
    }

    public static func intention(_ nature: String, _ jour: String) -> String { "pilotage-periode:\(nature):\(jour)" }
}
