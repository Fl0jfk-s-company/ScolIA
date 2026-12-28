import Foundation

// « Familles à prévenir » (socle 8, N8 et N13). Miroir de `FamillesAPrevenir.kt`. Journal, preuve et réglages : web.

public extension Module {
    static let famillesAPrevenir = Module(id: "familles_a_prevenir", titre: "Familles à prévenir", ordre: 244, symbole: "phone.arrow.up.right")
}

public struct BilanAvis: Decodable, Equatable, Sendable {
    public let prevenues: Int
    public let lues: Int
    public let aVerifier: Int
    public let nonJointes: Int
}

public struct FamilleAPrevenir: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let libelle: String
    public let eleve: String?
    public let destinataire: String
    public let echeance: String
    public let enRetard: Bool
}

public struct SmsRecu: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let recuLe: String
    public let expediteur: String
    public let personne: String?
    public let texte: String
    public let traite: Bool
}

private struct ResultatAppel: Encodable {
    let resultat: String
}

public extension ApiClient {
    func bilanAvis() async throws -> BilanAvis { try await get("/notifications/bilan") }

    func famillesAPrevenir() async throws -> [FamilleAPrevenir] { try await get("/notifications/a-prevenir") }

    func noterResultatAppel(_ id: String, resultat: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/notifications/a-prevenir/\(seg(id))/resultat", corps: try Self.encodeur.encode(ResultatAppel(resultat: resultat)), cle: cle)
    }

    func smsRecus() async throws -> [SmsRecu] { try await get("/notifications/sms-recus") }

    func traiterSms(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/notifications/sms-recus/\(seg(id))/traiter", corps: nil, cle: cle)
    }
}

public enum FamillesAPrevenir {
    public static let declaration = DeclarationModule(.famillesAPrevenir) { c in c.profil == .personnel && c.aEtablissement("notifications.avis_voir") }

    public static let resultats: [(String, String)] = [
        ("joint", "Jointe"),
        ("message_laisse", "Message laissé"),
        ("pas_de_reponse", "Pas de réponse"),
        ("numero_faux", "Numéro faux"),
        ("courrier_envoye", "Courrier envoyé"),
    ]

    public static let messageCoupure = "Pas de réseau : rien n'a été noté."

    public static func resume(_ b: BilanAvis) -> String {
        "Aujourd'hui : \(b.prevenues) destinataire(s), \(b.lues) ont ouvert, \(b.aVerifier) à vérifier, \(b.nonJointes) non joint(s)."
    }
}
