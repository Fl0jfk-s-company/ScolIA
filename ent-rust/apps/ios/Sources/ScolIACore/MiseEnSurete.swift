import Foundation

// MARK: Accueil et sûreté (socle 14, lot AC4a) : alerte de mise en sûreté (PPMS)
// Miroir de `MiseEnSurete.kt`. Sources : `ent-types/src/accueil.rs` (`AlerteSaisieDto`, `AlerteDto`, `PointageSaisieDto`,
// `PresentsAlerteDto`), `ent-db/src/accueil_ac4.rs`. Le serveur décide de tout (droit `accueil.alerte`, une seule alerte
// ouverte par établissement, heures du serveur, une alerte levée ne se rouvre pas). « Qui est là » ne rend que des
// compteurs et des identifiants : les noms se demandent un à un avec les droits de la personne et ne sont jamais gardés.

public struct AlerteSurete: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let kind: String
    /// Obligatoire : un champ absent ne doit jamais se lire « alerte réelle » par défaut.
    public let exercice: Bool
    public let declencheeLe: String
    public let leveeLe: String?

    public init(id: String, kind: String, exercice: Bool, declencheeLe: String, leveeLe: String? = nil) {
        self.id = id; self.kind = kind; self.exercice = exercice; self.declencheeLe = declencheeLe; self.leveeLe = leveeLe
    }
    public var estExercice: Bool { exercice }
}

/// `GET /accueil/alerte/presents` : compteurs et identifiants, aucun nom.
public struct PresentsAlerte: Codable, Equatable, Sendable {
    public let produiteLe: String
    public let alerte: AlerteSurete
    public let elevesEnClasse: Int?
    public let internes: Int?
    public let visiteurs: Int?
    public let enSecurite: Int?
    public let aChercher: [String]?

    public init(produiteLe: String, alerte: AlerteSurete, elevesEnClasse: Int, internes: Int, visiteurs: Int, enSecurite: Int, aChercher: [String]) {
        self.produiteLe = produiteLe; self.alerte = alerte; self.elevesEnClasse = elevesEnClasse; self.internes = internes
        self.visiteurs = visiteurs; self.enSecurite = enSecurite; self.aChercher = aChercher
    }
}

public struct DeclencherAlerteBody: Codable, Equatable, Sendable {
    public let kind: String
    public let exercice: Bool
    public init(kind: String, exercice: Bool = false) { self.kind = kind; self.exercice = exercice }
}

public struct PointageAlerteBody: Codable, Equatable, Sendable {
    public let eleveId: String
    public let statut: String
    public init(eleveId: String, statut: String) { self.eleveId = eleveId; self.statut = statut }
}

public extension Module {
    static let miseEnSurete = Module(id: "miseEnSurete", titre: "Mise en sûreté", ordre: 122, symbole: "exclamationmark.triangle.fill")
}

public enum MiseEnSurete {
    public static let action = "accueil.alerte"

    /// Déclencher, lever, voir les présents et pointer : `accueil.alerte`, portée établissement.
    public static let declaration = DeclarationModule(.miseEnSurete, priorite: 12) { c in
        c.profil == .personnel && c.aEtablissement(action)
    }

    public static let kinds = ["incendie", "intrusion", "confinement", "evacuation", "autre"]
    public static let statutsPointage = ["en_securite", "manquant"]

    /// Après une erreur de transport l'issue est incertaine : relire l'état avant de renvoyer (le serveur refuse une seconde alerte).
    public static let messageCoupure = "La connexion a échoué : l'alerte n'est peut-être pas partie. Rouvrez l'écran pour vérifier avant de renvoyer ; appelez aussi le numéro d'urgence de l'établissement."

    public static func libelleKind(_ k: String) -> String {
        switch k {
        case "incendie": return "Incendie"
        case "intrusion": return "Intrusion"
        case "confinement": return "Confinement"
        case "evacuation": return "Évacuation"
        case "autre": return "Autre danger"
        default: return k
        }
    }

    public static func libelleStatut(_ s: String) -> String {
        switch s {
        case "en_securite": return "En sécurité"
        case "manquant": return "Manquant"
        default: return s
        }
    }

    /// « Alerte réelle » ou « Exercice », jamais confondus.
    public static func nature(_ a: AlerteSurete) -> String { a.estExercice ? "Exercice" : "Alerte réelle" }
    public static func titre(_ a: AlerteSurete) -> String { "\(nature(a)) : \(libelleKind(a.kind).lowercased())" }

    public static func questionDeclencher(_ b: DeclencherAlerteBody) -> String {
        b.exercice ? "Lancer un exercice « \(libelleKind(b.kind).lowercased()) » ?" : "Déclencher une alerte réelle « \(libelleKind(b.kind).lowercased()) » ?"
    }

    public static func avertissementDeclencher(_ b: DeclencherAlerteBody) -> String {
        b.exercice
            ? "C'est un exercice : l'alerte est enregistrée comme tel. Sauf réglage contraire, les personnels reçoivent un avis marqué « EXERCICE ». Elle se lève ici quand il est terminé."
            : "L'alerte est enregistrée avec votre nom et l'heure. Sauf réglage contraire, les personnels sont prévenus sur ScolIA ; ni les secours ni les familles ne le sont. Déclenchez la sonnerie ou le signal de l'établissement et appelez le 17, le 18 ou le 112."
    }

    /// Heure `HH:MM` (heure de l'appareil, ou du fuseau donné) ; le texte brut si illisible.
    public static func heure(_ iso: String, fuseau: TimeZone = .current) -> String {
        let a = ISO8601DateFormatter()
        a.formatOptions = [.withInternetDateTime]
        let b = ISO8601DateFormatter()
        b.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        guard let d = a.date(from: iso) ?? b.date(from: iso) else { return iso }
        var cal = Calendar(identifier: .gregorian)
        cal.timeZone = fuseau
        let c = cal.dateComponents([.hour, .minute], from: d)
        return String(format: "%02d:%02d", c.hour ?? 0, c.minute ?? 0)
    }

    public static func resume(_ p: PresentsAlerte) -> String {
        let e = p.elevesEnClasse ?? 0, i = p.internes ?? 0, v = p.visiteurs ?? 0, s = p.enSecurite ?? 0, c = (p.aChercher ?? []).count
        return "\(e) élève\(e > 1 ? "s" : "") en classe, \(i) interne\(i > 1 ? "s" : ""), \(v) visiteur\(v > 1 ? "s" : "") · \(s) pointé\(s > 1 ? "s" : "") en sécurité · \(c) à chercher"
    }

    /// Nom affiché d'un élève à chercher : le nom si la personne a le droit de le lire, sinon une référence courte.
    public static func nomOuReference(_ id: String, _ nom: String?) -> String { nom ?? "Élève (réf. \(id.prefix(8)))" }

    public static func intentionDeclencher(_ b: DeclencherAlerteBody) -> String { "alerte:\(b.kind):\(b.exercice)" }
    public static func intentionLever(_ id: String) -> String { "alerte-lever:\(id)" }
    public static func intentionPointer(_ b: PointageAlerteBody) -> String { "alerte-pointage:\(b.eleveId):\(b.statut)" }

    /// Familles d'intentions : un succès oublie les clés sœurs gardées après un échec incertain (sinon une réponse périmée serait rejouée).
    public static let familleDeclencher = "alerte:"
    public static func famillePointer(_ b: PointageAlerteBody) -> String { "alerte-pointage:\(b.eleveId):" }

    /// Mention sous la liste : une liste vide ne prouve rien si l'appel du jour n'est pas fait.
    public static func messageListeVide(_ p: PresentsAlerte) -> String {
        (p.elevesEnClasse ?? 0) + (p.internes ?? 0) > 0
            ? "Personne à chercher : tous les élèves comptés sont pointés. Les élèves sans appel du jour ne figurent pas ici."
            : "Aucun élève compté : l'appel du jour n'est peut-être pas fait. Cette liste ne remplace pas le pointage sur place."
    }

    /// Phrase après un déclenchement réussi.
    public static func infoDeclenchee(_ a: AlerteSurete) -> String { "\(titre(a)), déclenchée à \(heure(a.declencheeLe))." }
}

public extension ApiClient {
    /// `GET /accueil/alerte` : l'alerte ouverte, ou `nil`. Lecture directe, aucune copie hors ligne.
    func alerteOuverte() async throws -> AlerteSurete? { try await get("/accueil/alerte") }

    func declencherAlerte(_ corps: DeclencherAlerteBody, cle: String? = nil) async throws -> AlerteSurete {
        try decoder(try await envoyer("POST", "/accueil/alerte", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func leverAlerte(_ id: String, cle: String? = nil) async throws -> AlerteSurete {
        try decoder(try await envoyer("POST", "/accueil/alerte/\(seg(id))/lever", corps: Data("{}".utf8), cle: cle))
    }

    /// Facultatif, après le déclenchement : l'auteur confirme que c'est bien lui.
    func confirmerAlerte(_ id: String, preuve: String) async throws {
        _ = try await envoyer("POST", "/accueil/alerte/\(seg(id))/confirmer", corps: try Self.encodeur.encode(ConfirmationAlerteCorps(confirmation: preuve)))
    }

    func presentsAlerte() async throws -> PresentsAlerte { try await get("/accueil/alerte/presents") }

    /// 201 sans corps.
    func pointerAlerte(_ corps: PointageAlerteBody, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/accueil/alerte/pointages", corps: try Self.encodeur.encode(corps), cle: cle)
    }
}

// MARK: Signal d'un témoin (socle 14, AS10)

public struct SignalerDangerBody: Codable, Equatable, Sendable {
    public let kind: String
    public let lieu: String
    public init(kind: String, lieu: String) { self.kind = kind; self.lieu = lieu }
}

public extension Module {
    static let signalerDanger = Module(id: "signalerDanger", titre: "Signaler un danger", ordre: 219, symbole: "exclamationmark.bubble.fill")
}

/// Tout personnel signale un danger ; la direction est prévenue par le serveur.
public enum SignalerDanger {
    public static let declaration = DeclarationModule(.signalerDanger) { c in c.profil == .personnel }

    public static let lieuMax = 120

    public static func envoyable(_ b: SignalerDangerBody) -> Bool {
        let l = b.lieu.trimmingCharacters(in: .whitespacesAndNewlines)
        return !l.isEmpty && l.count <= lieuMax
    }

    public static func intention(_ b: SignalerDangerBody) -> String { "danger:\(b.kind):\(b.lieu)" }

    public static let messageEnvoye = "Signal envoyé à la direction."
    public static let messageCoupure = "La connexion a échoué : le signal n'est peut-être pas parti. Prévenez la direction de vive voix et, en cas de danger, appelez le 17, le 18 ou le 112."
}

public extension ApiClient {
    /// 201 sans corps.
    func signalerDanger(_ corps: SignalerDangerBody, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/accueil/alerte/signalements", corps: try Self.encodeur.encode(corps), cle: cle)
    }
}

// MARK: Consignes PPMS (socle 14, AS9)

public struct ConsignePpms: Codable, Equatable, Sendable, Identifiable {
    public let id: String
    public let rubrique: String
    public let titre: String
    public let contenu: String
}

public extension ApiClient {
    /// Le serveur filtre ce que chacun a le droit de lire.
    func consignesPpms() async throws -> [ConsignePpms] { try await get("/accueil/ppms") }
}
