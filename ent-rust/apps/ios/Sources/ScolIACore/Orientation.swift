import Foundation

// MARK: Orientation (socle 37, lot OR2) : mes activités et pointage de la présence
// Miroir de `Orientation.kt`. Sources : `ent-db/src/orientation_or2.rs` (`ActiviteResume`, `ParticipationVue`).
// Le serveur décide de tout (droits, états) ; plan, activités, public, intervenants et bilan restent sur le web (D-003).

/// `GET /orientation/mes-activites` : activité publiée, tenue ou au bilan. Instants UTC (RFC 3339), affichés à l'heure de Paris.
public struct ActiviteOrientation: Codable, Identifiable, Equatable, Sendable {
    public let id: String
    public let titre: String
    public let debut: String
    public let fin: String
    public let lieu: String?
    public let typeLibelle: String?
    /// `impose` ou `volontaires`.
    public let modePublic: String?
    /// `publiee`, `tenue` ou `bilan`.
    public let etat: String
    public let capacite: Int?
    public let inscrits: Int?
    public let enAttente: Int?

    public init(id: String, titre: String, debut: String, fin: String, lieu: String? = nil, typeLibelle: String? = nil,
                modePublic: String? = nil, etat: String, capacite: Int? = nil, inscrits: Int? = nil, enAttente: Int? = nil) {
        self.id = id
        self.titre = titre
        self.debut = debut
        self.fin = fin
        self.lieu = lieu
        self.typeLibelle = typeLibelle
        self.modePublic = modePublic
        self.etat = etat
        self.capacite = capacite
        self.inscrits = inscrits
        self.enAttente = enAttente
    }
}

/// `GET /orientation/activites/{id}/participations`.
public struct ParticipantOrientation: Codable, Identifiable, Equatable, Sendable {
    public var id: String { eleveId }
    public let eleveId: String
    public let nom: String
    public let prenom: String
    public let classe: String?
    /// `imposee`, `volontaire` ou `attente`.
    public let inscription: String
    /// `inconnue`, `present`, `absent` ou `excuse`.
    public let presence: String

    public init(eleveId: String, nom: String, prenom: String, classe: String? = nil, inscription: String, presence: String) {
        self.eleveId = eleveId
        self.nom = nom
        self.prenom = prenom
        self.classe = classe
        self.inscription = inscription
        self.presence = presence
    }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur valide.
public enum Orientation {
    public static let presences = ["present", "absent", "excuse"]

    private static func instant(_ s: String) -> Date? {
        let a = ISO8601DateFormatter()
        a.formatOptions = [.withInternetDateTime]
        if let d = a.date(from: s) { return d }
        let b = ISO8601DateFormatter()
        b.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        return b.date(from: s)
    }

    private static func formateur(_ modele: String) -> DateFormatter {
        let f = DateFormatter()
        f.locale = Locale(identifier: "fr_FR")
        f.timeZone = TimeZone(identifier: "Europe/Paris")
        f.dateFormat = modele
        return f
    }

    /// `26/05/2027 de 09:00 à 12:00` (heure de Paris) ; sur deux jours : `du … au …`. Texte reçu tel quel si illisible.
    public static func plage(_ debut: String, _ fin: String) -> String {
        guard let d = instant(debut), let f = instant(fin) else { return debut }
        let jour = formateur("dd/MM/yyyy"), heure = formateur("HH:mm")
        if jour.string(from: d) == jour.string(from: f) {
            return "\(jour.string(from: d)) de \(heure.string(from: d)) à \(heure.string(from: f))"
        }
        return "du \(jour.string(from: d)) \(heure.string(from: d)) au \(jour.string(from: f)) \(heure.string(from: f))"
    }

    public static func libelleEtat(_ e: String) -> String {
        switch e {
        case "publiee": return "À venir"
        case "tenue": return "Tenue"
        case "bilan": return "Bilan fait"
        default: return e
        }
    }

    public static func libellePresence(_ p: String) -> String {
        switch p {
        case "present": return "Présent"
        case "absent": return "Absent"
        case "excuse": return "Absent excusé"
        default: return "Non pointé"
        }
    }

    public static func libelleInscription(_ i: String) -> String {
        switch i {
        case "imposee": return "Imposée"
        case "volontaire": return "Volontaire"
        default: return "Liste d'attente"
        }
    }

    /// Le pointage s'ouvre sur une activité publiée ou tenue (le serveur refuse avant l'heure) et jamais pour la liste d'attente.
    public static func peutPointer(_ a: ActiviteOrientation, _ p: ParticipantOrientation) -> Bool {
        (a.etat == "publiee" || a.etat == "tenue") && p.inscription != "attente"
    }

    /// Pointés sur à pointer, hors liste d'attente : « 12 sur 18 pointés ».
    public static func avancement(_ l: [ParticipantOrientation]) -> String {
        let retenus = l.filter { $0.inscription != "attente" }
        let pointes = retenus.filter { $0.presence != "inconnue" }.count
        return "\(pointes) sur \(retenus.count) pointés"
    }

    /// Un même pointage est la même intention (clé d'idempotence rejouée si l'issue est incertaine).
    public static func intention(activite: String, eleve: String, presence: String) -> String {
        "orientation-pointage:\(activite)\u{1F}\(eleve)\u{1F}\(presence)"
    }
}

// MARK: Appels

public extension ApiClient {
    func mesActivitesOrientation() async throws -> [ActiviteOrientation] { try await get("/orientation/mes-activites") }

    func participantsOrientation(_ activite: String) async throws -> [ParticipantOrientation] {
        try await get("/orientation/activites/\(q(activite))/participations")
    }

    /// `POST …/participations/{eleve}/pointage` (alias mobile du `PUT`).
    func pointerOrientation(activite: String, eleve: String, presence: String, cle: String? = nil) async throws -> ParticipantOrientation {
        try await post("/orientation/activites/\(q(activite))/participations/\(q(eleve))/pointage", ["presence": presence], cle: cle)
    }
}
