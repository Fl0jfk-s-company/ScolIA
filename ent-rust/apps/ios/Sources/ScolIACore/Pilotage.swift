import Foundation

// « Pilotage » (socle 47, lots PI1 à PI4), miroir de `Pilotage.kt` : le tableau de bord de la direction et des adjoints, en
// lecture seule : une période (mois en cours, aujourd'hui, année scolaire), les tuiles du profil, leurs valeurs et la comparaison
// à la même période de l'an dernier. Routes `GET /pilotage/periodes?nature=` (périodes existantes, droit `pilotage.lire` : aucune n'est
// créée), `GET /pilotage/tableau?profil=&periode_id=`, `GET /pilotage/comparaison?code=&periode_id=`.
// Le serveur décide de tout (droits, seuil k, masquage secondaire). Une cellule masquée n'a aucun nombre dans la réponse :
// l'appli affiche « — » et la raison, jamais un zéro ni un écart chiffré. Aucune donnée de personne. Rien hors ligne.

/// Une période existante de l'établissement (`debut` et `fin` au format `AAAA-MM-JJ`, bornes comprises).
public struct PeriodePilotage: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    /// `jour`, `semaine`, `mois`, `trimestre`, `periode_evaluation` ou `annee`.
    public let nature: String
    public let debut: String
    public let fin: String
    public init(id: String, nature: String, debut: String, fin: String) { self.id = id; self.nature = nature; self.debut = debut; self.fin = fin }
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
    /// « Simulation » pour un chiffre financier non officiel pendant le doublon.
    public let mention: String?
    public var id: String { code }
    public init(code: String, libelle: String, largeur: Int? = 1, epinglee: Bool? = false, valeurs: [ValeurPilotage]? = nil, mention: String? = nil) {
        self.code = code; self.libelle = libelle; self.largeur = largeur; self.epinglee = epinglee; self.valeurs = valeurs; self.mention = mention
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
    /// Chiffres repris de l'ancien logiciel quand ScolIA n'a rien pour l'an dernier.
    public let externe: [ValeurExterne]?
    public let mention: String?
    public init(code: String, actuelle: [ValeurPilotage]? = [], periodePrecedenteId: String? = nil, precedente: [ValeurPilotage]? = [],
                externe: [ValeurExterne]? = [], mention: String? = nil) {
        self.code = code; self.actuelle = actuelle; self.periodePrecedenteId = periodePrecedenteId; self.precedente = precedente
        self.externe = externe; self.mention = mention
    }
}

public struct ValeurExterne: Decodable, Equatable, Sendable {
    public let cellule: String
    public let valeur: Double
    public init(cellule: String, valeur: Double) { self.cellule = cellule; self.valeur = valeur }
}

/// Une alerte de vigie sur l'établissement (droit `pilotage.vigies.lire`) : un chiffre agrégé qui a franchi un seuil.
public struct AlertePilotage: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let indicateurCode: String
    /// `au_dessus` ou `en_dessous`.
    public let sens: String
    public let seuil: Double
    public let valeur: Double
    /// `ouverte`, `accusee` ou `close`.
    public let etat: String
    public init(id: String, indicateurCode: String, sens: String, seuil: Double, valeur: Double, etat: String) {
        self.id = id; self.indicateurCode = indicateurCode; self.sens = sens; self.seuil = seuil; self.valeur = valeur; self.etat = etat
    }
}

public extension Module {
    static let pilotage = Module(id: "pilotage", titre: "Pilotage", ordre: 283, symbole: "chart.bar")
}

public extension ApiClient {
    /// Les périodes existantes d'une nature (droit `pilotage.lire`) ; aucune n'est créée par cette lecture.
    func periodesPilotage(_ nature: String) async throws -> [PeriodePilotage] { try await get(Pilotage.cheminPeriodes(nature)) }

    /// Les profils de tableau que la personne peut ouvrir (le serveur refuse les autres).
    func profilsPilotage() async throws -> [String] { try await get(Pilotage.cheminProfils) }

    /// Le tableau de bord d'un profil pour une période : les tuiles et leurs valeurs diffusables.
    func tableauPilotage(_ profil: String, _ periode: String) async throws -> TableauPilotage { try await get(Pilotage.cheminTableau(profil, periode)) }

    /// Les alertes de vigie pour une période ; vide pour un compte sans le droit (le serveur seul décide).
    func alertesPilotage(_ periode: String) async throws -> [AlertePilotage] {
        do { return try await get(Pilotage.cheminAlertes(periode)) }
        catch ErreurApi.interdit(_) { return [] }
    }

    /// Une valeur comparée à la même période de l'an dernier.
    func comparaisonPilotage(_ code: String, _ periode: String) async throws -> ComparaisonPilotage { try await get(Pilotage.cheminComparaison(code, periode)) }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle de diffusion : le serveur masque, l'appli n'affiche que ce qu'il rend.
public enum Pilotage {
    public static let declaration = DeclarationModule(.pilotage) { $0.profil == .personnel && $0.a("pilotage.lire") }

    public static let cheminPeriodes = "/pilotage/periodes"

    public static func cheminAlertes(_ periode: String) -> String { "/pilotage/alertes?periode_id=\(q(periode))" }

    /// « Effectif au jour J : 12, au-dessus de 10 (à traiter) » ; `libelle` vient de la tuile, à défaut le code.
    public static func ligneAlerte(_ a: AlertePilotage, _ libelle: String?) -> String {
        let sens = a.sens == "au_dessus" ? "au-dessus de" : "en dessous de"
        let etat = a.etat == "ouverte" ? "à traiter" : a.etat == "accusee" ? "prise en compte" : "close"
        return "\(libelle ?? a.indicateurCode) : \(nombre(a.valeur)), \(sens) \(nombre(a.seuil)) (\(etat))"
    }

    /// Natures de période proposées (jamais un intervalle libre) : code serveur et libellé.
    public static let natures: [(code: String, libelle: String)] = [("mois", "Mois en cours"), ("jour", "Aujourd'hui"), ("annee", "Année scolaire")]

    /// Profils de tableau (identifiants du serveur) et libellés.
    public static let profils: [(code: String, libelle: String)] = [
        ("direction", "Direction"), ("adjoint", "Adjoint"), ("cpe", "Vie scolaire"),
        ("secretariat", "Secrétariat"), ("gestion", "Gestion"), ("inclusion", "Inclusion"),
        ("professeur", "Professeur"), ("dpo", "Protection des données"),
    ]

    public static let cheminProfils = "/pilotage/profils"
    public static let aucunProfil = "Aucun tableau de bord n'est prévu pour votre fonction."

    /// Les profils à proposer : ceux que le serveur ouvre à la personne, dans l'ordre de l'appli.
    public static func profilsProposes(_ permis: [String]) -> [(code: String, libelle: String)] { profils.filter { permis.contains($0.code) } }

    /// Le profil affiché : le choix s'il est permis, sinon le premier permis.
    public static func profilAffiche(_ choix: String, _ proposes: [(code: String, libelle: String)]) -> String? {
        (proposes.first { $0.code == choix } ?? proposes.first)?.code
    }

    public static let aucunePeriode = "Aucune période calculée pour le moment : les chiffres sont calculés chaque nuit."
    public static let tableauVide = "Aucune tuile pour ce profil : le modèle ne contient pas encore d'indicateur disponible."
    public static let nonDisponible = "Non disponible : masqué, absent ou pas encore calculé."
    public static let nonCalculee = "Non calculée"
    public static let mention =
        "Des chiffres agrégés, jamais des personnes. Une valeur calculée sur trop peu d'élèves n'est pas diffusée : elle apparaît masquée (—), jamais à zéro. Le paramétrage et le recalcul se font sur le web."

    public static func cheminPeriodes(_ nature: String) -> String { "\(cheminPeriodes)?nature=\(q(nature))" }

    public static func cheminTableau(_ profil: String, _ periode: String) -> String { "/pilotage/tableau?profil=\(q(profil))&periode_id=\(q(periode))" }

    public static func cheminComparaison(_ code: String, _ periode: String) -> String { "/pilotage/comparaison?code=\(q(code))&periode_id=\(q(periode))" }

    /// La période de `nature` qui contient `jour` (`AAAA-MM-JJ`) : l'année scolaire ou le mois en cours, ou ce seul jour ; la plus récente par
    /// début si plusieurs la contiennent. `nil` si le jour est illisible ou si aucune période n'est calculée (jamais une période inventée).
    public static func periodeDuJour(_ l: [PeriodePilotage], _ nature: String, _ jour: String) -> PeriodePilotage? {
        let j = String(jour.prefix(10))
        guard j.count == 10 else { return nil }
        return l.filter { $0.nature == nature && String($0.debut.prefix(10)) <= j && j <= String($0.fin.prefix(10)) }.max { $0.debut < $1.debut }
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
        var l = c.mention.map { [$0] } ?? []
        l.append("Cette période :")
        let actuelle = c.actuelle ?? []
        l += actuelle.isEmpty ? [nonDisponible] : actuelle.map(ligne)
        l.append("Même période l'an dernier :")
        let precedente = c.precedente ?? []
        let externe = c.externe ?? []
        if c.periodePrecedenteId == nil && !externe.isEmpty {
            l += externe.map { "\($0.cellule) : \(nombre($0.valeur)) (source externe)" }
        } else if c.periodePrecedenteId == nil { l.append(nonCalculee) } else { l += precedente.isEmpty ? [nonDisponible] : precedente.map(ligne) }
        return l
    }
}
