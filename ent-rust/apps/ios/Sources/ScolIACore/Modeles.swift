import Foundation

// Modèles JSON de l'API ScolIA (`ent-rust/crates/ent-api`), copiés des DTO serveur.
// Décodage avec `.convertFromSnakeCase` (voir `ApiClient.decodeur`), sauf les types
// passkey qui transportent du JSON WebAuthn en camelCase (décodeur sans stratégie).
// Dates : chaînes ISO 8601 ; états : chaînes, comme dans `ent-types`.

public let clientMobile = "mobile"

// MARK: - JSON libre (options WebAuthn)

/// Valeur JSON quelconque, pour transporter les options WebAuthn sans les altérer.
public enum JSONValue: Codable, Equatable, Sendable {
    case objet([String: JSONValue])
    case tableau([JSONValue])
    case texte(String)
    case nombre(Double)
    case booleen(Bool)
    case nul

    public init(from decoder: Decoder) throws {
        let c = try decoder.singleValueContainer()
        if c.decodeNil() { self = .nul }
        else if let b = try? c.decode(Bool.self) { self = .booleen(b) }
        else if let n = try? c.decode(Double.self) { self = .nombre(n) }
        else if let s = try? c.decode(String.self) { self = .texte(s) }
        else if let a = try? c.decode([JSONValue].self) { self = .tableau(a) }
        else { self = .objet(try c.decode([String: JSONValue].self)) }
    }

    public func encode(to encoder: Encoder) throws {
        var c = encoder.singleValueContainer()
        switch self {
        case .objet(let o): try c.encode(o)
        case .tableau(let a): try c.encode(a)
        case .texte(let s): try c.encode(s)
        case .nombre(let n): try c.encode(n)
        case .booleen(let b): try c.encode(b)
        case .nul: try c.encodeNil()
        }
    }

    public subscript(cle: String) -> JSONValue? {
        if case .objet(let o) = self { return o[cle] }
        return nil
    }

    public var texte: String? {
        if case .texte(let s) = self { return s }
        return nil
    }

    public var tableau: [JSONValue]? {
        if case .tableau(let a) = self { return a }
        return nil
    }
}

// MARK: - Session et identité

/// Défi passkey : options WebAuthn (`webauthn-rs`) + jeton opaque.
public struct PasskeyChallenge: Codable, Equatable, Sendable {
    public let token: String
    public let options: JSONValue
    public let expiresAt: String?

    enum CodingKeys: String, CodingKey {
        case token, options
        case expiresAt = "expires_at"
    }

    public init(token: String, options: JSONValue, expiresAt: String? = nil) {
        self.token = token
        self.options = options
        self.expiresAt = expiresAt
    }
}

// MARK: Invitation d'un agent (MB3b ; `ent-types/src/personnels.rs`)

/// Aperçu sans effet d'une invitation d'agent : ne la consomme pas.
public struct InvitationAgentApercu: Codable, Sendable, Equatable {
    public let etablissementId: String
    public let canal: String
    public let profil: String
    public let expireLe: String
    public let identiteExistante: Bool
    public let avantArrivee: Bool

    enum CodingKeys: String, CodingKey {
        case canal, profil
        case etablissementId = "etablissement_id"
        case expireLe = "expire_le"
        case identiteExistante = "identite_existante"
        case avantArrivee = "avant_arrivee"
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        etablissementId = try c.decode(String.self, forKey: .etablissementId)
        canal = try c.decode(String.self, forKey: .canal)
        profil = try c.decode(String.self, forKey: .profil)
        expireLe = try c.decode(String.self, forKey: .expireLe)
        identiteExistante = try c.decodeIfPresent(Bool.self, forKey: .identiteExistante) ?? false
        avantArrivee = try c.decodeIfPresent(Bool.self, forKey: .avantArrivee) ?? false
    }
}

/// Issue de l'acceptation. Aucune session n'est ouverte : la personne se connecte ensuite.
public struct InvitationAgentAcceptee: Codable, Sendable, Equatable {
    /// `compte_cree` ou `identite_rattachee`.
    public let resultat: String
    public let etablissementId: String
    public let passkeyAEnroler: Bool
    public let avantArrivee: Bool
    public let casquettes: [String]

    enum CodingKeys: String, CodingKey {
        case resultat, casquettes
        case etablissementId = "etablissement_id"
        case passkeyAEnroler = "passkey_a_enroler"
        case avantArrivee = "avant_arrivee"
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        resultat = try c.decode(String.self, forKey: .resultat)
        etablissementId = try c.decode(String.self, forKey: .etablissementId)
        passkeyAEnroler = try c.decodeIfPresent(Bool.self, forKey: .passkeyAEnroler) ?? false
        avantArrivee = try c.decodeIfPresent(Bool.self, forKey: .avantArrivee) ?? false
        casquettes = try c.decodeIfPresent([String].self, forKey: .casquettes) ?? []
    }
}

/// Ce que la personne invitée renseigne pour accepter. Jamais journalisé (mot de passe, jeton).
public struct InvitationAgentAcceptation: Sendable, Equatable, CustomStringConvertible {
    public var motDePasse: String?
    public var email: String?
    public var nomAffiche: String?
    /// Identité existante : confirmation explicite du rattachement, jamais implicite.
    public var confirmerRattachement: Bool

    public init(motDePasse: String? = nil, email: String? = nil, nomAffiche: String? = nil, confirmerRattachement: Bool = false) {
        self.motDePasse = motDePasse; self.email = email; self.nomAffiche = nomAffiche
        self.confirmerRattachement = confirmerRattachement
    }

    public var description: String { "InvitationAgentAcceptation(confirmerRattachement: \(confirmerRattachement))" }
}

/// Session ouverte. Le jeton n'apparaît jamais dans `description`.
public struct AuthSession: Codable, Sendable, CustomStringConvertible {
    public let token: String
    public let userId: String
    public let email: String
    public let etablissementId: String
    public let role: String
    public let expiresAt: String

    enum CodingKeys: String, CodingKey {
        case token, email, role
        case userId = "user_id"
        case etablissementId = "etablissement_id"
        case expiresAt = "expires_at"
    }

    public var description: String { "AuthSession(token: <masqué>, role: \(role))" }
}

/// Réponse de `POST /auth/login` : session à plat, ou second facteur passkey.
public struct LoginResponse: Codable, Sendable, CustomStringConvertible {
    public var description: String { "LoginResponse(mfaRequired: \(mfaRequired), role: \(role ?? "-"))" }
    public let mfaRequired: Bool
    public let token: String?
    public let userId: String?
    public let email: String?
    public let etablissementId: String?
    public let role: String?
    public let expiresAt: String?
    public let passkey: PasskeyChallenge?

    enum CodingKeys: String, CodingKey {
        case token, email, role, passkey
        case mfaRequired = "mfa_required"
        case userId = "user_id"
        case etablissementId = "etablissement_id"
        case expiresAt = "expires_at"
    }

    public var session: AuthSession? {
        guard !mfaRequired, let token, let userId, let email, let etablissementId, let role, let expiresAt else { return nil }
        return AuthSession(token: token, userId: userId, email: email, etablissementId: etablissementId, role: role, expiresAt: expiresAt)
    }
}

/// `GET /auth/me`.
public struct Me: Codable, Equatable, Sendable {
    public let userId: String
    public let email: String
    public let etablissementId: String
    public let role: String
    public let eleveId: String?
    public let passkeyCount: Int
    /// `complete` ou `enrolement` (passkey à enrôler avant tout, D-009).
    public let portee: String
    public let assurance: String
    public let client: String
    public let passkeyObligatoire: Bool
    /// L'élève lié est majeur (le serveur revérifie à chaque action).
    public let eleveMajeur: Bool

    public init(userId: String, email: String, etablissementId: String, role: String, eleveId: String? = nil,
                passkeyCount: Int = 0, portee: String = "complete", assurance: String = "", client: String = "",
                passkeyObligatoire: Bool = false, eleveMajeur: Bool = false) {
        self.userId = userId; self.email = email; self.etablissementId = etablissementId; self.role = role
        self.eleveId = eleveId; self.passkeyCount = passkeyCount; self.portee = portee
        self.assurance = assurance; self.client = client; self.passkeyObligatoire = passkeyObligatoire
        self.eleveMajeur = eleveMajeur
    }

    public init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        userId = try c.decode(String.self, forKey: .userId)
        email = try c.decode(String.self, forKey: .email)
        etablissementId = try c.decode(String.self, forKey: .etablissementId)
        role = try c.decode(String.self, forKey: .role)
        eleveId = try c.decodeIfPresent(String.self, forKey: .eleveId)
        passkeyCount = try c.decodeIfPresent(Int.self, forKey: .passkeyCount) ?? 0
        portee = try c.decodeIfPresent(String.self, forKey: .portee) ?? "complete"
        assurance = try c.decodeIfPresent(String.self, forKey: .assurance) ?? ""
        client = try c.decodeIfPresent(String.self, forKey: .client) ?? ""
        passkeyObligatoire = try c.decodeIfPresent(Bool.self, forKey: .passkeyObligatoire) ?? false
        eleveMajeur = try c.decodeIfPresent(Bool.self, forKey: .eleveMajeur) ?? false
    }
}

/// Droit effectif (`GET /roles/mes-droits`, D-017).
public struct Droit: Codable, Equatable, Sendable {
    public let action: String
    public let portee: String
    public let cibles: [String]?
    public init(action: String, portee: String, cibles: [String]? = nil) {
        self.action = action; self.portee = portee; self.cibles = cibles
    }
}

/// Réponse de `POST /devices/push` (MB0, DS3 : jamais le jeton, seulement l'identifiant de l'inscription).
public struct PushDevice: Codable, Equatable, Sendable {
    public let id: String
    public let platform: String?
}

public struct EtablissementPublic: Codable, Sendable {
    public let id: String
    public let slug: String
    public let nom: String
}

public struct SessionAppareil: Codable, Identifiable, Sendable {
    public let id: String
    public let client: String
    public let assurance: String
    public let appareil: String?
    public let createdAt: String
    public let lastSeenAt: String
    public let expiresAt: String
    public let courante: Bool
}

// MARK: - EDT et appel

public struct EdtCreneau: Codable, Identifiable, Sendable {
    public let id: String
    public let classe: String
    public let matiereLibelle: String
    public let profUserId: String
    public let profLabel: String?
    /// 1 = lundi … 7 = dimanche (ISO).
    public let jourSemaine: Int
    public let heureDebut: String
    public let heureFin: String
    public let salle: String?
}

public enum EtatAppel: String, CaseIterable, Codable, Sendable {
    case present, absent, retard
    public var libelle: String {
        switch self {
        case .present: return "Présent"
        case .absent: return "Absent"
        case .retard: return "En retard"
        }
    }
}

public struct AppelLigne: Codable, Identifiable, Equatable, Sendable {
    public let eleveId: String
    public let eleveLabel: String?
    public var etat: String
    /// Où est l'élève (« en sortie », « en stage », « prévenu »…), sans motif ; absent sinon.
    public var libelleCourt: String? = nil
    public var id: String { eleveId }
}

public struct Appel: Codable, Identifiable, Equatable, Sendable {
    public let id: String
    public let classe: String
    public let jour: String
    public var statut: String
    public let creneauId: String?
    public let matiereLibelle: String?
    public var lignes: [AppelLigne]
    /// « à 15 h 35 » : cours pas commencé, confirmation à demander avant de valider.
    public var coursAVenir: String? = nil
    /// Consignes de protection entre deux élèves de la feuille, sans motif.
    public var consignes: [String]? = nil
    public var estClos: Bool { statut == "clos" }
}

// MARK: - Famille et absences

public struct EnfantFamille: Codable, Identifiable, Hashable, Sendable {
    public let id: String
    public let nom: String
    public let prenom: String
    public let classe: String?
    public let peutVoirNotes: Bool
    public let peutVoirVs: Bool
    public let peutJustifierAbsence: Bool
    /// Ce responsable peut autoriser les sorties (le serveur reste juge). Absent : traité comme faux.
    public var peutAutoriserSorties: Bool? = nil
    /// Rubriques ouvertes à ce responsable. Absent (cache ou serveur plus ancien) : tout s'affiche, le serveur juge.
    public var rubriques: [String]? = nil

    public func ouvre(_ rubrique: String) -> Bool { rubriques?.contains(rubrique) ?? true }
}

public struct Absence: Codable, Identifiable, Sendable {
    public let id: String
    public let eleveId: String
    public let eleveLabel: String?
    public let debut: String
    public let fin: String
    public let motif: String
    public let statut: String
    public let motifJustif: String?
}

public struct CarnetEntree: Codable, Identifiable, Sendable {
    public let id: String
    public let dateEntree: String
    public let titre: String
    /// Texte du mot : montré avant de signer.
    public let corps: String?
}

public struct FamilleResume: Codable, Sendable {
    public let eleveId: String
    public let absencesAJustifier: [Absence]
    public let carnetASigner: [CarnetEntree]
    public let notes: [Note]
}

// MARK: - Notes, devoirs, cahier de textes

public struct Note: Codable, Identifiable, Sendable {
    public let id: String
    public let eleveId: String
    public let matiereId: String
    public let matiereLibelle: String?
    public let valeur: Double
    public let sur: Double
    public let dateNote: String
    public let libelle: String?
}

public struct NotePeriode: Codable, Identifiable, Sendable {
    public let id: String
    public let code: String
    public let libelle: String
    public let statut: String
}

public struct Devoir: Codable, Identifiable, Sendable {
    public let id: String
    public let periodeId: String
    public let matiereId: String
    public let matiereLibelle: String?
    public let classe: String
    public let titre: String
    public let dateDevoir: String
    public let sur: Double
}

public struct MoyenneMatiere: Codable, Sendable {
    public let matiereId: String
    public let matiereLibelle: String?
    public let periodeId: String
    public let moyenneSur20: Double
}

public struct EleveEffectif: Codable, Identifiable, Sendable {
    public let id: String
    public let nom: String
    public let prenom: String
}

public struct Effectif: Codable, Sendable {
    public let classe: String
    public let jour: String
    public let eleves: [EleveEffectif]
}

// MARK: - Messagerie, annonces

public struct MsgFil: Codable, Identifiable, Sendable {
    public let id: String
    public let eleveId: String
    public let eleveLabel: String?
    public let sujet: String
    public let lastMessageAt: String
    public let nbNonLus: Int
}

public struct MsgPiece: Codable, Identifiable, Sendable {
    public let id: String
    public let nom: String
    /// Absents d'un cache plus ancien.
    public let mimeType: String?
    public let tailleOctets: Int?
}

public struct Message: Codable, Identifiable, Sendable {
    public let id: String
    public let filId: String
    /// Absent d'un cache plus ancien.
    public let auteurUserId: String?
    public let auteurLabel: String?
    public let corps: String
    public let createdAt: String
    public let pieces: [MsgPiece]
    /// Traduction pour la langue du lecteur ; `corps` reste l'original.
    public let traduction: Traduction?
}

public struct FilDetail: Codable, Sendable {
    public let fil: MsgFil
    public let messages: [Message]
    /// `false` : lecture seule (fil gelé ou clos, participation suspendue).
    public let peutRepondre: Bool?
    /// Personnel : langue lue par la famille, quand ce n'est pas le français.
    public let langueFamille: String?
}

public struct Annonce: Codable, Identifiable, Sendable {
    public let id: String
    public let titre: String
    public let corps: String
    public let createdAt: String
}

/// Notification de l'ENT (`GET /notifications`) ; nommée ainsi pour ne pas masquer `Foundation.Notification`.
public struct NotificationEnt: Codable, Identifiable, Sendable {
    public let id: String
    public let eleveId: String?
    public let kind: String
    public let titre: String
    public let corps: String
    public let lu: Bool
    public let createdAt: String
}

// MARK: Signaler un incident (registre des violations, socle 27, complément G5)
// Source : `ent-types/src/rgpd_violations.rs` (`DeclarationBody`, `MaDeclarationDto`).

/// Corps de `POST /rgpd/violations/declarations` : une phrase obligatoire, des précisions facultatives.
public struct DeclarationIncidentBody: Codable, Equatable, Sendable {
    public let intitule: String
    public let description: String?
    /// Avis du déclarant : aucune donnée personnelle touchée. La direction requalifie ; l'horloge ne s'éteint pas.
    public let incidentSecurite: Bool

    public init(intitule: String, description: String? = nil, incidentSecurite: Bool = false) {
        self.intitule = intitule
        self.description = description
        self.incidentSecurite = incidentSecurite
    }
}

/// Ce que voit le déclarant (R-RG32) : la référence et l'avancement, rien d'autre.
public struct MaDeclaration: Codable, Identifiable, Sendable {
    public let id: String
    public let reference: String
    public let intitule: String
    public let connueLe: String
    /// `recue`, `en_cours` ou `close`.
    public let avancement: String
    public let message: String
}
