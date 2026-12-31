import Foundation

// Aide et état du service (socle 28, MS9 et MS10), miroir de `Aide.kt`. Routes `/aide*` et `/etat-service*`. Les fiches viennent du
// serveur, choisies pour le profil. L'état du service n'est jamais mis en cache (une vieille panne tromperait).

public struct FicheAide: Decodable, Equatable, Sendable, Identifiable {
    public let code: String
    public let titre: String?
    public let etapes: [String]?
    public let astuce: String?
    public let lue: Bool?
    public var id: String { code }
    public init(code: String, titre: String? = nil, etapes: [String]? = nil, astuce: String? = nil, lue: Bool? = false) {
        self.code = code; self.titre = titre; self.etapes = etapes; self.astuce = astuce; self.lue = lue
    }
}

public struct NouveauteAide: Decodable, Equatable, Sendable, Identifiable {
    public let version: String
    public let notes: [String]?
    public let vue: Bool?
    public var id: String { version }
}

/// Les taux de prise en main, pour la direction, se lisent sur le web.
public struct VueAide: Decodable, Equatable, Sendable {
    public let parcours: [FicheAide]?
    public let fiches: [FicheAide]?
    public let nouveautes: [NouveauteAide]?
}

struct MarquerAide: Encodable, Sendable {
    let code: String
    let fait: Bool
}

public struct BandeauService: Decodable, Equatable, Sendable {
    public let titre: String?
    public let panne: Bool?
}

public struct PointIncident: Decodable, Equatable, Sendable {
    public let texte: String?
    public let le: String?
}

public struct IncidentService: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let titre: String?
    public let composant: String?
    public let gravite: String?
    public let debutLe: String?
    public let finLe: String?
    public let compteRendu: String?
    public let points: [PointIncident]?
}

public struct MaintenanceService: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let description: String?
    public let debutLe: String?
    public let finLe: String?
}

public struct AvisNonParti: Decodable, Equatable, Sendable, Identifiable {
    public let eleveId: String
    public let eleve: String?
    public let classe: String?
    public var id: String { eleveId }
}

public struct AvisNonPartis: Decodable, Equatable, Sendable {
    public let total: Int?
    public let eleves: [AvisNonParti]?
}

public struct EtatService: Decodable, Equatable, Sendable {
    public let enCours: [IncidentService]?
    public let maintenances: [MaintenanceService]?
    public let passes: [IncidentService]?
    public let alerte: Bool?
    public let peutAlerter: Bool?
    public let avis: AvisNonPartis?
}

struct ReglerAlerteService: Encodable, Sendable {
    let faite: Bool
}

public extension Module {
    static let aide = Module(id: "aide", titre: "Aide", ordre: 145, symbole: "questionmark.circle")
}

public enum Aide {
    /// Tout le monde : une question ou une panne n'attend aucun droit.
    public static let declaration = DeclarationModule(.aide) { _ in true }

    public static let toutVaBien = "Tout fonctionne."
    public static let rienTrouve = "Aucune fiche ne répond. Essayez d'autres mots, ou signalez le problème dans « Mon accueil »."
    public static let rienIci = "Pas de fiche pour cet écran. Toute l'aide est dans « Aide »."

    /// Écran de l'appli → adresse web équivalente, que le serveur relie à ses fiches.
    private static let ecrans: [String: String] = [
        "monAccueil": "/web/mon-accueil",
        "notifications": "/web/notifications",
        "messagerie": "/web/messages",
        "profil": "/web/securite",
        "droitsDonnees": "/web/rgpd",
        "consultationsDossier": "/web/mes-donnees/consultations",
        "violationsOuvertes": "/web/rgpd/violations",
        "absences": "/web/absences",
        "notes": "/web/evaluations",
        "bulletins": "/web/evaluations",
        "saisieNotes": "/web/evaluations",
        "appreciations": "/web/evaluations/appreciations",
        "conseilsClasse": "/web/conseils-classe",
        "agenda": "/web/cahier/agenda",
        "finSeance": "/web/cahier",
        "edt": "/web/edt/semaine",
        "factures": "/web/mes-factures",
        "prelevements": "/web/mes-prelevements",
        "porte_monnaie": "/web/porte-monnaie",
        "mesCoordonnees": "/web/mes-coordonnees",
        "autorisations": "/web/autorisations",
        "reinscription": "/web/reinscription",
        "rencontres": "/web/rencontres",
        "accueil_visites": "/web/rendez-vous",
        "parler": "/web/suivi/parler",
        "appel": "/web/appel",
        "mesAbsences": "/web/personnel/absences",
        "materiel": "/web/materiel",
        "voyages": "/web/voyages",
        "verificationAppels": "/web/assiduite",
        "dossier_assiduite": "/web/assiduite",
        "fileDiscipline": "/web/discipline",
        "signaler": "/web/discipline",
        "visiteurs": "/web/visiteurs",
        "remiseEleve": "/web/accueil-remise",
        "relancesFamilles": "/web/recouvrement",
        "support": "/web/support",
        "aide": "/web/etat-service",
    ]

    public static func ecranWeb(_ module: String) -> String? { ecrans[module] }

    public static func chemin(_ question: String, ecran: String? = nil) -> String {
        if let ecran { return "/aide/recherche?ecran=\(q(ecran))" }
        return "/aide/recherche?q=\(q(String(question.trimmingCharacters(in: .whitespacesAndNewlines).prefix(200))))"
    }

    public static func codeNouveaute(_ version: String) -> String { "nouveautes.\(version)" }

    public static func avancement(_ parcours: [FicheAide]) -> String {
        "\(parcours.filter { $0.lue ?? false }.count) sur \(parcours.count) lues"
    }

    public static func composant(_ c: String?) -> String {
        switch c {
        case "web": return "ENT sur ordinateur"
        case "mobile": return "Applications mobiles"
        case "avis_absence": return "Avis d'absence"
        case "courriels": return "Courriels"
        case "sms": return "SMS"
        case "documents": return "Documents et fichiers"
        case "sauvegardes": return "Sauvegardes"
        default: return "Service"
        }
    }

    public static func gravite(_ g: String?) -> String {
        switch g {
        case "panne": return "Panne"
        case "degrade": return "Service ralenti"
        default: return "Information"
        }
    }

    public static func detail(_ i: IncidentService) -> String {
        "\(gravite(i.gravite)) · \(composant(i.composant)) · depuis le \(ParlerQuelquun.dateHeure(i.debutLe ?? ""))"
            + (i.finLe.map { ", rétabli le \(ParlerQuelquun.dateHeure($0))" } ?? "")
    }

    public static func creneau(_ m: MaintenanceService) -> String {
        "Du \(ParlerQuelquun.dateHeure(m.debutLe ?? "")) au \(ParlerQuelquun.dateHeure(m.finLe ?? ""))"
    }

    /// Avis d'absence qui ne sont pas partis : la famille est à appeler. `nil` : rien à dire.
    public static func avis(_ a: AvisNonPartis?) -> String? {
        guard let n = a?.total, n > 0 else { return nil }
        return n == 1 ? "1 avis d'absence n'est pas parti aujourd'hui : appelez la famille."
            : "\(n) avis d'absence ne sont pas partis aujourd'hui : appelez les familles."
    }
}

public extension ApiClient {
    func aide() async throws -> VueAide { try await get("/aide") }

    /// Une question en langage courant, ou l'aide d'un écran.
    func chercherAide(_ question: String, ecran: String? = nil) async throws -> [FicheAide] { try await get(Aide.chemin(question, ecran: ecran)) }

    func marquerAide(_ code: String, fait: Bool = true) async throws {
        _ = try await envoyer("PUT", "/aide/suivi", corps: try Self.encodeur.encode(MarquerAide(code: code, fait: fait)))
    }

    func etatService() async throws -> EtatService { try await get("/etat-service") }

    func reglerAlerteService(_ active: Bool) async throws {
        _ = try await envoyer("PUT", "/etat-service/alerte", corps: try Self.encodeur.encode(ReglerAlerteService(faite: active)))
    }
}
