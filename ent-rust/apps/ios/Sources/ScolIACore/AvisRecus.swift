import Foundation

// Ce que j'ai reçu (socle 8, lots N8 et N14), miroir de la fin de `Notifications.kt`.
// Routes `GET /notifications/avis`, `POST /notifications/avis/{id}/ouvrir|accuser`, `GET …/pourquoi`, `POST /notifications/tout-lu`.
// Les avis remis à **moi** seulement, jamais le contenu d'un message (il se lit dans l'ENT). Jamais en cache hors ligne.

public struct AvisRecu: Decodable, Equatable, Identifiable, Sendable {
    public let avisId: String
    public let libelle: String
    public let urgence: String
    /// `remis`, `ouvert`, `lu`, `accuse`, `repondu`.
    public let statut: String
    public let annule: Bool
    public let remisLe: String?
    public let ouvertLe: String?
    public let canaux: [String]
    /// Un geste « J'ai pris connaissance » est attendu (urgence 2 ou 3) et pas encore fait.
    public let accuseAttendu: Bool
    public var id: String { avisId }

    enum CodingKeys: String, CodingKey { case avisId, libelle, urgence, statut, annule, remisLe, ouvertLe, canaux, accuseAttendu }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        avisId = try c.decode(String.self, forKey: .avisId)
        libelle = try c.decode(String.self, forKey: .libelle)
        urgence = try c.decodeIfPresent(String.self, forKey: .urgence) ?? "u1"
        statut = try c.decodeIfPresent(String.self, forKey: .statut) ?? "remis"
        annule = try c.decodeIfPresent(Bool.self, forKey: .annule) ?? false
        remisLe = try c.decodeIfPresent(String.self, forKey: .remisLe)
        ouvertLe = try c.decodeIfPresent(String.self, forKey: .ouvertLe)
        canaux = try c.decodeIfPresent([String].self, forKey: .canaux) ?? []
        accuseAttendu = try c.decodeIfPresent(Bool.self, forKey: .accuseAttendu) ?? false
    }

    public init(avisId: String, libelle: String = "Avis", urgence: String = "u1", statut: String = "remis", annule: Bool = false,
                remisLe: String? = nil, ouvertLe: String? = nil, canaux: [String] = [], accuseAttendu: Bool = false) {
        self.avisId = avisId; self.libelle = libelle; self.urgence = urgence; self.statut = statut; self.annule = annule
        self.remisLe = remisLe; self.ouvertLe = ouvertLe; self.canaux = canaux; self.accuseAttendu = accuseAttendu
    }
}

public struct CanalAvis: Decodable, Equatable, Sendable {
    public let canal: String
    public let statut: String
    public init(canal: String, statut: String) { self.canal = canal; self.statut = statut }
}

/// `GET /notifications/avis/{id}/pourquoi`.
public struct PourquoiAvis: Decodable, Equatable, Sendable {
    public let libelle: String
    public let raison: String
    public let canaux: [CanalAvis]

    enum CodingKeys: String, CodingKey { case libelle, raison, canaux }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        libelle = try c.decode(String.self, forKey: .libelle)
        raison = try c.decode(String.self, forKey: .raison)
        canaux = try c.decodeIfPresent([CanalAvis].self, forKey: .canaux) ?? []
    }

    public init(libelle: String, raison: String, canaux: [CanalAvis] = []) {
        self.libelle = libelle; self.raison = raison; self.canaux = canaux
    }
}

struct ToutLuCorps: Encodable { let eleveId: String? }
struct ToutLuReponse: Decodable { let nombre: Int }

public extension ApiClient {
    func mesAvisRecus() async throws -> [AvisRecu] { try await get("/notifications/avis") }

    /// Ouvrir un avis : il vaut lu et arrête les rappels par SMS ou e-mail devenus inutiles. 404 : avis qui n'est pas à moi.
    func ouvrirAvis(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/notifications/avis/\(seg(id))/ouvrir", corps: Data("{}".utf8), cle: cle)
    }

    /// « J'ai pris connaissance » : geste explicite, jamais déduit d'une ouverture. 409 : l'avis ne demande pas d'accusé.
    func accuserAvis(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/notifications/avis/\(seg(id))/accuser", corps: Data("{}".utf8), cle: cle)
    }

    func pourquoiAvis(_ id: String) async throws -> PourquoiAvis { try await get("/notifications/avis/\(seg(id))/pourquoi") }

    /// Tout marquer lu : l'affichage seulement, un accusé attendu reste attendu. Renvoie le nombre d'éléments marqués.
    func toutMarquerLu(eleveId: String? = nil, cle: String? = nil) async throws -> Int {
        let r: ToutLuReponse = try decoder(try await envoyer("POST", "/notifications/tout-lu", corps: try Self.encodeur.encode(ToutLuCorps(eleveId: eleveId)), cle: cle))
        return r.nombre
    }
}

/// Logique d'écran pure de « Ce que j'ai reçu ».
public enum AvisRecus {
    public static let intentionToutLu = "avis-tout-lu"
    public static func intention(_ id: String) -> String { "avis-accuse:\(id)" }

    /// Les avis à accuser d'abord, puis du plus récent au plus ancien.
    public static func trier(_ l: [AvisRecu]) -> [AvisRecu] {
        l.sorted { a, b in
            if a.accuseAttendu != b.accuseAttendu { return a.accuseAttendu }
            return (a.remisLe ?? "") > (b.remisLe ?? "")
        }
    }

    public static func etat(_ a: AvisRecu) -> String {
        if a.annule { return "Annulé par l'établissement" }
        if a.accuseAttendu { return "À confirmer : « J'ai pris connaissance »" }
        if a.statut == "accuse" || a.statut == "repondu" { return "Pris en compte" }
        if a.statut == "lu" || a.statut == "ouvert" || a.ouvertLe != nil { return "Lu" }
        return "Non lu"
    }

    public static func libelleCanal(_ c: String) -> String {
        switch c {
        case "inapp": return "dans l'application"
        case "push": return "notification du téléphone"
        case "email": return "e-mail"
        case "sms": return "SMS"
        default: return c
        }
    }

    public static func canaux(_ a: AvisRecu) -> String {
        a.canaux.isEmpty ? "dans l'application" : a.canaux.map(libelleCanal).joined(separator: ", ")
    }

    public static func libelleRaison(_ code: String) -> String {
        switch code {
        case "responsable_lien_actif", "responsable_sans_compte": return "Vous êtes déclaré(e) responsable de l'élève concerné."
        case "eleve": return "Vous êtes l'élève concerné."
        default: return "Vous faites partie des personnes à prévenir pour cet avis."
        }
    }

    /// Issue d'un envoi en clair : jamais le code du serveur.
    public static func libelleStatutEnvoi(_ s: String) -> String {
        switch s {
        case "remise", "transmise": return "envoyé"
        case "planifiee", "reservee": return "prévu"
        case "ignoree": return "inutile, déjà lu"
        default: return "non abouti"
        }
    }

    public static func libellesCanaux(_ p: PourquoiAvis) -> String {
        p.canaux.isEmpty ? "Aucun envoi" : p.canaux.map { "\(libelleCanal($0.canal)) (\(libelleStatutEnvoi($0.statut)))" }.joined(separator: ", ")
    }

    public static func aAccuser(_ l: [AvisRecu]) -> Int { l.filter { $0.accuseAttendu && !$0.annule }.count }
}
