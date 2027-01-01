import Foundation

// Orientation (socle 37), suite : activités et inscription, pointage par l'encadrant, carnet, Parcoursup. Miroir de `OrientationSuite.kt`.
// Sources : `ent-api/src/orientation_or2.rs`, `orientation_or4.rs`, `orientation_or7.rs`. Le serveur juge tout. Décodé avec `.convertFromSnakeCase`.

/// `GET /orientation/eleves/{id}/activites` : une activité proposée à l'élève ou suivie par lui.
public struct ActiviteEleveOrientation: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let titre: String
    public let description: String?
    public let debut: String
    public let lieu: String?
    public let volontaires: Bool
    /// `volontaire`, `attente`, `imposee` ou rien.
    public let inscription: String?
    public let presence: String?
    public let complet: Bool
    public let ouverte: Bool

    public init(id: String, titre: String, description: String? = nil, debut: String, lieu: String? = nil, volontaires: Bool = false,
                inscription: String? = nil, presence: String? = nil, complet: Bool = false, ouverte: Bool = false) {
        self.id = id; self.titre = titre; self.description = description; self.debut = debut; self.lieu = lieu
        self.volontaires = volontaires; self.inscription = inscription; self.presence = presence; self.complet = complet; self.ouverte = ouverte
    }
}

/// `GET /orientation/mes-encadrements` : une activité dont la personne est encadrante.
public struct ActiviteEncadree: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let titre: String
    public let debut: String
    public let lieu: String?
    public let participants: Int
}

/// `GET /orientation/activites/{id}/participants`.
public struct ParticipantOrientation: Decodable, Equatable, Identifiable, Sendable {
    public let eleveId: String
    public let nom: String
    public let prenom: String
    public let inscription: String
    public let presence: String?
    public var id: String { eleveId }
}

/// `GET /orientation/parcoursup/voeux` : un vœu que l'élève a choisi de déclarer (toujours facultatif).
public struct VoeuParcoursup: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let typeFormation: String
    public let formationLibelle: String
    public let etablissementLibelle: String?
}

public struct NouveauVoeuParcoursup: Encodable, Equatable, Sendable {
    public let typeFormation: String
    public let formationLibelle: String
    public let etablissementLibelle: String?
    public init(typeFormation: String, formationLibelle: String, etablissementLibelle: String? = nil) {
        self.typeFormation = typeFormation; self.formationLibelle = formationLibelle; self.etablissementLibelle = etablissementLibelle
    }
}

/// `GET /orientation/parcoursup/fiche` : la fiche Avenir, rendue seulement à partir de la date nationale.
public struct FicheAvenir: Decodable, Equatable, Sendable {
    public let etat: String
    public let valeurs: [ValeurFicheAvenir]?
}

/// `GET /orientation/parcoursup/fiche/demandes` : les demandes de correction de l'élève, avec la réponse reçue.
public struct DemandeCorrectionFiche: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let texte: String
    public let reponse: String?
}

public struct NouvelleDemandeCorrection: Encodable, Equatable, Sendable {
    public let texte: String
    public init(texte: String) { self.texte = texte }
}

public struct ValeurFicheAvenir: Decodable, Equatable, Sendable {
    public let libelle: String
    public let texte: String?
}

public struct AvisChefOrientation: Decodable, Equatable, Sendable {
    public let formationLibelle: String
    public let avisLibelle: String
}

public struct ModifEntreeCarnet: Encodable, Equatable, Sendable {
    public let titre: String
    public let contenu: String?
    public let visibilite: String
    public let version: Int
    public init(titre: String, contenu: String? = nil, visibilite: String, version: Int) {
        self.titre = titre; self.contenu = contenu; self.visibilite = visibilite; self.version = version
    }
}

struct PointageOrientationBody: Encodable, Sendable { let presence: String }

public enum OrientationSuite {
    public static let presences: [(code: String, libelle: String)] = [("present", "Présent"), ("absent", "Absent"), ("excuse", "Excusé")]
    public static let typesFormation: [(code: String, libelle: String)] = [
        ("licence", "Licence"), ("but", "BUT"), ("bts", "BTS"), ("cpge", "Prépa"), ("ecole", "École"),
        ("apprentissage", "Apprentissage"), ("autre", "Autre"),
    ]

    public static func libellePresence(_ p: String?) -> String { presences.first { $0.code == p }?.libelle ?? "Non pointé" }

    public static func etatInscription(_ a: ActiviteEleveOrientation) -> String {
        switch a.presence {
        case "present": return "Présent"
        case "absent": return "Absent"
        case "excuse": return "Excusé"
        default: break
        }
        switch a.inscription {
        case "attente": return "Sur liste d'attente"
        case "imposee": return "Attendu"
        case .some: return "Inscrit"
        case .none: return a.complet ? "Complet : liste d'attente ouverte" : ""
        }
    }

    /// Seul l'élève s'inscrit ou se désinscrit, sur une activité de volontaires qui n'a pas commencé.
    public static func inscriptible(_ a: ActiviteEleveOrientation, profil: Profil) -> Bool { profil == .eleve && a.volontaires && a.ouverte }
}

public extension ApiClient {
    func activitesOrientationEleve(_ eleve: String) async throws -> [ActiviteEleveOrientation] {
        try await get("/orientation/eleves/\(seg(eleve))/activites")
    }

    func inscrireActiviteOrientation(_ eleve: String, activite: String, inscrire: Bool, cle: String? = nil) async throws {
        let geste = inscrire ? "inscription" : "retrait"
        _ = try await envoyer("POST", "/orientation/eleves/\(seg(eleve))/activites/\(seg(activite))/\(geste)", corps: Data("{}".utf8), cle: cle)
    }

    func mesEncadrementsOrientation() async throws -> [ActiviteEncadree] { try await get("/orientation/mes-encadrements") }

    func participantsOrientation(_ activite: String) async throws -> [ParticipantOrientation] {
        try await get("/orientation/activites/\(seg(activite))/participants")
    }

    func pointerOrientation(_ activite: String, eleve: String, presence: String, cle: String? = nil) async throws {
        let corps = try Self.encodeur.encode(PointageOrientationBody(presence: presence))
        _ = try await envoyer("POST", "/orientation/activites/\(seg(activite))/presences/\(seg(eleve))", corps: corps, cle: cle)
    }

    func modifierCarnetOrientation(_ id: String, _ modif: ModifEntreeCarnet, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/orientation/carnet/\(seg(id))/modification", corps: try Self.encodeur.encode(modif), cle: cle)
    }

    func supprimerCarnetOrientation(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/orientation/carnet/\(seg(id))/suppression", corps: Data("{}".utf8), cle: cle)
    }

    func voeuxParcoursup(_ eleve: String) async throws -> [VoeuParcoursup] {
        try await get("/orientation/parcoursup/voeux?eleve_id=\(q(eleve))")
    }

    func declarerVoeuParcoursup(_ voeu: NouveauVoeuParcoursup, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/orientation/parcoursup/voeux", corps: try Self.encodeur.encode(voeu), cle: cle)
    }

    func retirerVoeuParcoursup(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/orientation/parcoursup/voeux/\(seg(id))/retrait", corps: Data("{}".utf8), cle: cle)
    }

    func demandesCorrectionFiche() async throws -> [DemandeCorrectionFiche] {
        try await get("/orientation/parcoursup/fiche/demandes")
    }

    func demanderCorrectionFiche(_ demande: NouvelleDemandeCorrection, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/orientation/parcoursup/fiche/demandes", corps: try Self.encodeur.encode(demande), cle: cle)
    }

    /// Rien tant que la date nationale de consultation n'est pas atteinte (le serveur rend `null`).
    func ficheAvenir(_ eleve: String) async throws -> FicheAvenir? {
        try await get("/orientation/parcoursup/fiche?eleve_id=\(q(eleve))")
    }

    func avisChefOrientation(_ eleve: String) async throws -> [AvisChefOrientation] {
        try await get("/orientation/parcoursup/avis?eleve_id=\(q(eleve))")
    }
}
