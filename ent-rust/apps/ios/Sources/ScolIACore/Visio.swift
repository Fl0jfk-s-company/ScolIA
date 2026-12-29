import Foundation

// « Aujourd'hui en visio » (socle 33, VI9) : salles du jour, appels entre collègues, salle d'attente, admission, sortie.
// Miroir de `Visio.kt`. Le serveur décide de chaque entrée ; le jeton média ne sort jamais d'`EntreeVisio` et ne se garde
// nulle part. Sources : `ent-api/src/visio_classe.rs`, `ent-db/src/visio_classe.rs`. Jamais de cache hors ligne.

public extension Module {
    static let visio = Module(id: "visio", titre: "Visio", ordre: 83, symbole: "video")
}

/// D'où l'on entre dans une salle.
public enum SourceVisio: Hashable, Sendable {
    case salle(contexte: String, id: String)
    case appeler(conversationId: String)
    case decrocher(appelId: String)
}

public struct SalleDuJour: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { contexte + contexteId }
    public let contexte: String
    public let contexteId: String
    public let debut: String
    public let fin: String
    public let hote: Bool
    public init(contexte: String, contexteId: String, debut: String, fin: String, hote: Bool) {
        self.contexte = contexte; self.contexteId = contexteId; self.debut = debut; self.fin = fin; self.hote = hote
    }
}

public struct AppelEntrant: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { appelId }
    public let appelId: String
    public let conversationId: String
    public let appelant: String
    public let le: String
}

public struct ParticipantSalle: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { personneId }
    public let personneId: String
    public let nom: String
    public let role: String
    public let invite: Bool
    public let admis: Bool
    public init(personneId: String, nom: String, role: String, invite: Bool = false, admis: Bool = false) {
        self.personneId = personneId; self.nom = nom; self.role = role; self.invite = invite; self.admis = admis
    }
}

public struct EtatSalle: Decodable, Equatable, Sendable {
    public let role: String
    public let participants: [ParticipantSalle]
}

public struct CreneauEnseignant: Decodable, Equatable, Sendable {
    public let creneauId: String
    public let elevePrenom: String?
    public let eleveNom: String?
    public let responsableNom: String?
    public init(creneauId: String, elevePrenom: String? = nil, eleveNom: String? = nil, responsableNom: String? = nil) {
        self.creneauId = creneauId; self.elevePrenom = elevePrenom; self.eleveNom = eleveNom; self.responsableNom = responsableNom
    }
}

private struct AdmissionVisio: Encodable {
    let personneId: String
    let admettre: Bool
    enum CodingKeys: String, CodingKey { case personneId = "personne_id", admettre }
}

private struct ReponseAppelVisio: Encodable { let accepte: Bool }

public extension ApiClient {
    func visioDuJour() async throws -> [SalleDuJour] { try await get("/visio/du-jour") }
    func visioAppelsEntrants() async throws -> [AppelEntrant] { try await get("/visio/appels/entrants") }
    func visioMesCreneaux() async throws -> [CreneauEnseignant] { try await get("/rencontres/mes-creneaux") }
    func visioEtat(_ sessionId: String) async throws -> EtatSalle { try await get("/visio/sessions/\(seg(sessionId))") }

    /// Demande à entrer (salle), lance un appel ou y répond. On peut redemander tant qu'on est en salle d'attente.
    func visioEntrer(_ source: SourceVisio) async throws -> EntreeVisio {
        let chemin: String
        var corps = Data("{}".utf8)
        switch source {
        case .salle(let contexte, let id): chemin = "/visio/salles/\(seg(contexte))/\(seg(id))/rejoindre"
        case .appeler(let conversation): chemin = "/visio/appels/conversation/\(seg(conversation))"
        case .decrocher(let appel):
            chemin = "/visio/appels/\(seg(appel))/reponse"
            corps = try Self.encodeur.encode(ReponseAppelVisio(accepte: true))
        }
        return try decoder(try await envoyer("POST", chemin, corps: corps))
    }

    func visioRefuser(_ appelId: String) async throws {
        _ = try await envoyer("POST", "/visio/appels/\(seg(appelId))/reponse", corps: try Self.encodeur.encode(ReponseAppelVisio(accepte: false)))
    }

    func visioAdmettre(_ sessionId: String, personneId: String, admettre: Bool) async throws {
        _ = try await envoyer("POST", "/visio/sessions/\(seg(sessionId))/admission",
                              corps: try Self.encodeur.encode(AdmissionVisio(personneId: personneId, admettre: admettre)))
    }

    func visioQuitter(_ sessionId: String) async throws {
        _ = try await envoyer("POST", "/visio/sessions/\(seg(sessionId))/quitter", corps: Data("{}".utf8))
    }

    func visioTerminer(_ sessionId: String) async throws {
        _ = try await envoyer("POST", "/visio/sessions/\(seg(sessionId))/terminer", corps: Data("{}".utf8))
    }
}

public enum Visio {
    /// Comme le web : personnels, familles et élèves.
    public static let declaration = DeclarationModule(.visio) { _ in true }

    /// La sonnerie dure peu : appels relus souvent ; la salle (présents, attente) toutes les 5 secondes.
    public static let relectureNanosecondes: UInt64 = 5_000_000_000

    public static let aucuneSalle = "Aucune salle aujourd'hui. Vos cours à distance, rendez-vous et réunions en visio apparaissent ici le jour même."
    public static let rappel = "Caméra jamais obligatoire. Rien n'est enregistré."
    public static let attente = "Vous êtes dans la salle d'attente : vous entrerez dès que l'hôte vous aura admis."
    public static let salleFermee = "La salle a été fermée, ou l'hôte vous en a fait sortir."
    public static let salleIntrouvable = "Cette salle n'est pas accessible : elle n'existe plus, n'est pas confirmée, ou n'est pas la vôtre."
    public static let appelIndisponible = "Cet appel n'est plus disponible."
    public static let appelImpossible = "Cette conversation ne permet pas d'appeler."
    public static let personneEnAttente = "Personne n'attend pour le moment."

    public static func libelleContexte(_ contexte: String) -> String {
        switch contexte {
        case "seance": return "Cours à distance"
        case "rdv": return "Rendez-vous"
        case "reunion": return "Réunion"
        case "conseil": return "Conseil de classe"
        case "instance": return "Instance"
        case "permanence": return "Permanence"
        default: return "Salle"
        }
    }

    public static func libelleEntree(_ hote: Bool) -> String { hote ? "Ouvrir la salle" : "Rejoindre" }

    public static func estHote(_ role: String?) -> Bool { role == "hote" || role == "cohote" }

    public static func libelleParticipant(_ p: ParticipantSalle) -> String {
        let role: String
        switch p.role {
        case "hote": role = " (hôte)"
        case "cohote": role = " (co-hôte)"
        case "observateur": role = " (observateur)"
        default: role = ""
        }
        return p.nom + role + (p.invite ? ", sans compte" : "")
    }

    public static func enAttente(_ l: [ParticipantSalle]) -> [ParticipantSalle] { l.filter { !$0.admis } }
    public static func presents(_ l: [ParticipantSalle]) -> [ParticipantSalle] { l.filter { $0.admis } }

    /// « Paul Durand, au sujet de Lina Durand » : le nom de la famille attendue, pour les rendez-vous d'un enseignant.
    public static func avecQui(_ c: CreneauEnseignant) -> String {
        let eleve = [c.elevePrenom, c.eleveNom].compactMap { $0 }.joined(separator: " ")
        switch (c.responsableNom, eleve.isEmpty) {
        case (.some(let r), false): return "\(r), au sujet de \(eleve)"
        case (.some(let r), true): return r
        case (.none, false): return "Famille de \(eleve)"
        default: return "Famille"
        }
    }

    /// Libellé d'une salle : la famille attendue si on la connaît, sinon le type de salle.
    public static func libelle(_ s: SalleDuJour, _ creneaux: [CreneauEnseignant]) -> String {
        creneaux.first { $0.creneauId == s.contexteId }.map(avecQui) ?? libelleContexte(s.contexte)
    }

    /// Message d'un échec d'entrée, selon ce qu'on essayait de faire.
    public static func messageErreur(_ source: SourceVisio, _ e: Error) -> String {
        if case ErreurApi.introuvable = e {
            switch source {
            case .appeler: return appelImpossible
            case .decrocher: return appelIndisponible
            case .salle: return salleIntrouvable
            }
        }
        return VisioRdv.messageErreur(e)
    }
}
