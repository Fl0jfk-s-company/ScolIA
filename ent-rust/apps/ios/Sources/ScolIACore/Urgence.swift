import Foundation

// « Alerte d'urgence » (socle 8, lot N10), miroir d'`Urgence.kt` : la direction déclenche en deux gestes (aperçu, confirmation), lance
// un exercice, publie un point de situation, lève l'alerte ou corrige un envoi par erreur, et suit les accusés de réception. Chacun,
// quel que soit son rôle, voit les alertes qu'il a reçues et confirme « J'ai pris connaissance ». Le serveur décide de tout. Tant qu'aucun
// fournisseur n'est branché, la remise est simulée : l'écran le dit. Jamais gardé hors ligne.

public struct ModeleUrgence: Decodable, Equatable, Identifiable, Sendable {
    public let code: String
    public let titre: String
    public let texte: String
    public let personnalise: Bool
    public let actif: Bool
    public let revuLe: String?
    public let revisionDue: Bool
    /// Se déclenche seul (sinon : suite d'une alerte en cours).
    public let declenchable: Bool
    public var id: String { code }
}

public struct AudienceUrgence: Decodable, Equatable, Sendable {
    public let personnels: Int
    public let familles: Int
    /// Exclus par une mesure de protection : la direction décide d'un contact individuel.
    public let exclus: Int
    public let nonJoignables: Int
}

public struct ApercuUrgence: Decodable, Equatable, Sendable {
    public let preparationId: String
    public let modele: String
    public let texte: String
    public let exercice: Bool
    public let audience: AudienceUrgence
    public let remiseSimulee: Bool
    public let expireLe: String?
}

public struct AlerteUrgence: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let modele: String
    public let exercice: Bool
    public let texte: String
    /// `en_cours`, `levee` ou `annulee`.
    public let statut: String
    public let suiteDe: String?
    public let declencheLe: String?
    public let closLe: String?
    public let audience: AudienceUrgence
    public let remiseSimulee: Bool
}

public struct TauxUrgence: Decodable, Equatable, Sendable {
    public let total: Int
    public let accuses: Int
}

public struct SansAccuseUrgence: Decodable, Equatable, Identifiable, Sendable {
    public let compteId: String
    public let nom: String?
    public var id: String { compteId }
}

public struct SuiviUrgence: Decodable, Equatable, Sendable {
    public let urgence: AlerteUrgence
    public let personnels: TauxUrgence
    public let familles: TauxUrgence
    public let sansAccuse: [SansAccuseUrgence]
    public let nonJoignables: Int
    public let exclus: Int
    public let suites: [AlerteUrgence]
}

/// `GET /notifications/urgence/mes-alertes` : une alerte que **j'ai reçue**.
public struct AlerteRecue: Decodable, Equatable, Identifiable, Sendable {
    public let urgenceId: String
    public let modele: String
    public let exercice: Bool
    public let texte: String
    public let statut: String
    public let declencheLe: String?
    public let accuseLe: String?
    public var id: String { urgenceId }
}

struct DemandeUrgenceCorps: Encodable {
    let modele: String
    let exercice: Bool
    let avecFamilles: Bool
    let phrase: String?
    let suiteDe: String?
}

struct DeclencherUrgenceCorps: Encodable { let preparationId: String }
/// « C'est bien moi », après l'envoi d'une alerte.
struct ConfirmationAlerteCorps: Encodable { let confirmation: String }

public extension Module {
    static let urgence = Module(id: "urgence", titre: "Alerte d'urgence", ordre: 286, symbole: "exclamationmark.triangle")
}

public extension ApiClient {
    /// Les modèles validés à froid de l'établissement.
    func urgenceModeles() async throws -> [ModeleUrgence] { try await get("/notifications/urgence/modeles") }

    /// Alertes en cours puis récentes (tableau de la direction).
    func urgenceAlertes() async throws -> [AlerteUrgence] { try await get("/notifications/urgence") }

    /// Premier geste : l'aperçu (texte exact, audience comptée). Rien n'est envoyé.
    func urgencePreparer(modele: String, exercice: Bool, avecFamilles: Bool = false, phrase: String? = nil, suiteDe: String? = nil) async throws -> ApercuUrgence {
        let p = phrase?.trimmingCharacters(in: .whitespacesAndNewlines)
        let corps = DemandeUrgenceCorps(modele: modele, exercice: exercice, avecFamilles: avecFamilles, phrase: (p?.isEmpty ?? true) ? nil : p, suiteDe: suiteDe)
        return try decoder(try await envoyer("POST", "/notifications/urgence/preparer", corps: try Self.encodeur.encode(corps), cle: nil))
    }

    /// Deuxième geste : confirme l'aperçu (usage unique, trois minutes). `cle` : clé d'idempotence de l'intention.
    func urgenceDeclencher(_ preparationId: String, cle: String? = nil) async throws -> AlerteUrgence {
        try decoder(try await envoyer("POST", "/notifications/urgence/declencher", corps: try Self.encodeur.encode(DeclencherUrgenceCorps(preparationId: preparationId)), cle: cle))
    }

    /// Facultatif, après l'envoi : l'auteur confirme que c'est bien lui. L'alerte est déjà partie quoi qu'il arrive.
    func urgenceConfirmer(_ id: String, preuve: String) async throws {
        _ = try await envoyer("POST", "/notifications/urgence/\(seg(id))/confirmer", corps: try Self.encodeur.encode(ConfirmationAlerteCorps(confirmation: preuve)))
    }

    func urgenceSuivi(_ id: String) async throws -> SuiviUrgence { try await get("/notifications/urgence/\(seg(id))/suivi") }

    /// Les alertes que j'ai reçues (en cours, ou des dernières 24 heures).
    func mesAlertesUrgence() async throws -> [AlerteRecue] { try await get("/notifications/urgence/mes-alertes") }

    /// « J'ai pris connaissance » : geste explicite, rejouable sans effet. 404 : alerte qui n'est pas à moi.
    func accuserAlerteUrgence(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/notifications/urgence/\(seg(id))/accuser", corps: Data("{}".utf8), cle: cle)
    }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur décide.
public enum Urgence {
    public static let declaration = DeclarationModule(.urgence) { c in c.profil == .personnel && c.a("notifications.urgence.declencher") }

    public static let simulee = "Remise simulée : aucun fournisseur n'est encore branché. Aucune notification, aucun SMS et aucun e-mail ne part ; l'alerte, le suivi et les accusés fonctionnent pour de bon."
    public static let confirmerTitre = "Confirmer que c'est bien vous"
    public static let confirmerFacultatif = "Facultatif : l'alerte est déjà partie."
    public static let confirmerPasskey = "Confirmer avec ma passkey"
    public static let plusTard = "Plus tard"
    public static let confirmee = "Confirmé : c'est bien vous."
    public static let nonConfirmee = "Non confirmé : l'alerte est bien partie."
    public static let aucuneAlerte = "Aucune alerte en cours."
    public static let apercuExplication = "Voici exactement ce qui sera envoyé. Rien ne part tant que vous ne confirmez pas."
    public static let vraieAlerte = "VRAIE ALERTE"
    public static let vraieAlerteExplication = "Ce n'est pas un exercice : les personnes jointes agiront."
    public static let phraseMax = 200
    public static let exerciceFamilles = "Joindre aussi les familles pendant l'exercice"

    public static let modelePoint = "point_de_situation"
    public static let modeleFin = "fin_alerte"
    public static let modeleErreur = "envoye_par_erreur"

    public static func libelleStatut(_ code: String, exercice: Bool = false) -> String {
        switch code {
        case "en_cours": return exercice ? "Exercice en cours" : "En cours"
        case "levee": return exercice ? "Exercice terminé" : "Alerte levée"
        case "annulee": return "Envoyée par erreur"
        default: return "État inconnu"
        }
    }

    /// Modèles qui se déclenchent seuls, ceux de l'établissement désactivés écartés.
    public static func declenchables(_ l: [ModeleUrgence]) -> [ModeleUrgence] { l.filter { $0.declenchable && $0.actif } }

    public static func modelesARevoir(_ l: [ModeleUrgence]) -> Int { l.filter { $0.revisionDue }.count }

    public static func phraseValide(_ p: String) -> Bool { p.trimmingCharacters(in: .whitespacesAndNewlines).count <= phraseMax }

    /// Un point de situation dit ce qui a changé : la phrase est obligatoire (le serveur refuse sans phrase).
    public static func phraseRequise(_ modele: String) -> Bool { modele == modelePoint }

    /// « 12 personnels, 480 familles ; 3 personnes exclues par une mesure de protection (contact individuel à décider) ; … »
    public static func resumeAudience(_ a: AudienceUrgence) -> String {
        var s = pluriel(a.personnels, "personnel", "personnels")
        if a.familles > 0 { s += ", " + pluriel(a.familles, "famille", "familles") }
        if a.exclus > 0 { s += " ; " + pluriel(a.exclus, "personne exclue", "personnes exclues") + " par une mesure de protection (contact individuel à décider)" }
        if a.nonJoignables > 0 { s += " ; " + pluriel(a.nonJoignables, "personne sans moyen de la joindre", "personnes sans moyen de les joindre") }
        return s + "."
    }

    private static func pluriel(_ n: Int, _ un: String, _ plusieurs: String) -> String { "\(n) \(n <= 1 ? un : plusieurs)" }

    /// « 12 sur 18 (67 %) » ; rien à joindre : « Aucun ».
    public static func taux(_ t: TauxUrgence) -> String {
        t.total <= 0 ? "Aucun" : "\(t.accuses) sur \(t.total) (\(t.accuses * 100 / t.total) %)"
    }

    /// Alertes à confirmer en premier, puis la plus récente.
    public static func trierRecues(_ l: [AlerteRecue]) -> [AlerteRecue] {
        l.sorted { a, b in
            let aa = a.accuseLe == nil && a.statut == "en_cours"
            let bb = b.accuseLe == nil && b.statut == "en_cours"
            if aa != bb { return aa }
            return (a.declencheLe ?? "") > (b.declencheLe ?? "")
        }
    }

    /// Relecture de l'accueil tant qu'il est ouvert.
    public static let relectureAccueilNanos: UInt64 = 60_000_000_000

    /// Alertes en cours seulement (pas les exercices terminés ni les alertes levées) : ce que l'accueil affiche tout de suite.
    public static func enCours(_ l: [AlerteRecue]) -> [AlerteRecue] { trierRecues(l.filter { $0.statut == "en_cours" }) }

    public static func aConfirmer(_ l: [AlerteRecue]) -> Int { l.filter { $0.accuseLe == nil && $0.statut == "en_cours" }.count }

    /// En exercice, le texte porte déjà « EXERCICE » (posé par le serveur) ; le badge le répète sans rien changer.
    public static func badge(_ exercice: Bool) -> String? { exercice ? "EXERCICE" : nil }

    /// Avant l'envoi, les deux cas sont nommés : un exercice, ou une vraie alerte (case « exercice » oubliée).
    public static func badgeEnvoi(_ exercice: Bool) -> String { badge(exercice) ?? vraieAlerte }

    public static func boutonConfirmer(_ exercice: Bool) -> String { exercice ? "Lancer l'exercice" : "Envoyer une vraie alerte" }

    /// Ce qui vient de se passer : jamais « envoyée » quand rien n'est parti.
    public static func messageApresEnvoi(_ a: AlerteUrgence) -> String {
        let fait: String
        if a.suiteDe != nil {
            fait = "Le message est enregistré."
        } else {
            fait = a.exercice ? "L'exercice est lancé." : "L'alerte est déclenchée."
        }
        return a.remiseSimulee ? fait + " Remise simulée : aucune notification, aucun SMS, aucun e-mail n'est parti. Prévenez les personnes par un autre moyen." : fait
    }

    /// Une suite se nomme par ce qu'elle est : son état est celui de l'alerte d'origine.
    public static func titreSuite(_ modele: String) -> String {
        switch modele {
        case modelePoint: return "Point de situation"
        case modeleFin: return "Fin d'alerte"
        case modeleErreur: return "Envoyée par erreur"
        default: return "Message"
        }
    }

    /// Alertes d'origine seulement : les suites s'affichent dans le suivi de leur alerte.
    public static func suivables(_ l: [AlerteUrgence]) -> [AlerteUrgence] { l.filter { $0.suiteDe == nil } }

    public static func intentionDeclencher(_ preparationId: String) -> String { "urgence-declencher:\(preparationId)" }
    public static func intentionAccuser(_ id: String) -> String { "urgence-accuser:\(id)" }
}
