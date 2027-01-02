import Foundation

// MARK: Matériel (socle 44, lot M6) : scan d'une étiquette et signalement de panne
// Miroir de `Materiel.kt`. Sources : `ent-db/src/materiel_m1.rs` (`BienVue`, `InterventionSaisie`, `InterventionVue`).
// Le serveur décide de tout (droits, doublons, états) ; prêts, inventaire, réservations et file de suivi restent sur
// le web (D-003). Aucun nom de personne dans ces données.

/// `GET /materiel/biens/scan?etiquette=` : le bien désigné par l'étiquette (jamais l'emprunteur : `prete` seulement).
public struct BienScanne: Codable, Identifiable, Sendable {
    public let id: String
    public let etiquette: String
    public let categorie: String
    public let libelle: String
    public let numeroSerie: String?
    public let acquisLe: String?
    public let lieuLibelle: String?
    /// `en_service`, `en_reparation`, `perdu` ou `reforme`.
    public let etat: String
    public let version: Int?
    public let reservable: Bool?
    public let prete: Bool?
}

/// Corps de `POST /materiel/interventions` : un bien OU un lieu, une nature, une urgence, une description.
public struct SignalementMaterielBody: Codable, Equatable, Sendable {
    public let bienId: String?
    public let lieuLibelle: String?
    public let nature: String
    public let urgence: String
    public let description: String
    public let salleCode: String?

    public init(bienId: String? = nil, lieuLibelle: String? = nil, nature: String, urgence: String, description: String, salleCode: String? = nil) {
        self.bienId = bienId
        self.lieuLibelle = lieuLibelle
        self.nature = nature
        self.urgence = urgence
        self.description = description
        self.salleCode = salleCode
    }
}

/// Une demande d'intervention (`POST` et `GET /materiel/interventions`) ; `mienne` distingue celles du compte.
public struct DemandeMateriel: Codable, Identifiable, Sendable {
    public let id: String
    public let bienId: String?
    public let lieuLibelle: String?
    public let nature: String
    public let urgence: String
    public let description: String
    /// `ouverte`, `en_cours`, `resolue` ou `refusee`.
    public let etat: String
    public let version: Int?
    public let creeLe: String
    public let mienne: Bool?
    public let salleId: String?
    public let salleFermee: Bool?
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur valide.
public enum Materiel {
    public static let descriptionMax = 1000
    public static let etiquetteMax = 60
    public static let lieuMax = 120
    public static let prefixeCode = "MAT:"

    /// Code affiché dans une salle (RM4) : `SALLE:<code>`.
    public static let prefixeSalle = "SALLE:"

    public static func salleDuCode(_ code: String) -> String? {
        let t = code.trimmingCharacters(in: .whitespacesAndNewlines)
        guard t.hasPrefix(prefixeSalle) else { return nil }
        let c = String(t.dropFirst(prefixeSalle.count)).trimmingCharacters(in: .whitespacesAndNewlines)
        return (1...60).contains(c.unicodeScalars.count) ? c : nil
    }

    /// Après une erreur de transport l'issue est incertaine : renvoyer sans rien changer rejoue la même clé.
    public static let messageCoupure = "La connexion a échoué : la demande n'est peut-être pas partie. Renvoyez-la sans modifier le texte (elle ne sera pas enregistrée deux fois) ou ouvrez « Mes demandes » pour vérifier."

    public static let natures = ["panne", "besoin", "securite"]
    public static let urgences = ["basse", "normale", "haute"]

    static func net(_ s: String) -> String {
        var sortie = String.UnicodeScalarView()
        for u in s.replacingOccurrences(of: "\r\n", with: "\n").replacingOccurrences(of: "\r", with: "\n").unicodeScalars {
            sortie.append(u != "\n" && u.properties.generalCategory == .control ? " " : u)
        }
        return String(sortie).trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private static func longueur(_ s: String) -> Int { net(s).unicodeScalars.count }

    /// Étiquette contenue dans un code lu à la caméra (`MAT:<étiquette>`, contenu des étiquettes imprimées, lot M4).
    /// Un autre contenu (QR d'invitation, code-barres du commerce…) n'est pas une étiquette : `nil`.
    public static func etiquetteDuCode(_ code: String) -> String? {
        let t = code.trimmingCharacters(in: .whitespacesAndNewlines)
        guard t.hasPrefix(prefixeCode) else { return nil }
        return etiquetteSaisie(String(t.dropFirst(prefixeCode.count)))
    }

    /// Étiquette saisie à la main (ou issue d'un code) : 1 à 60 caractères, sans caractère de contrôle ; sinon `nil`.
    public static func etiquetteSaisie(_ saisie: String) -> String? {
        let t = saisie.trimmingCharacters(in: .whitespacesAndNewlines)
        let n = t.unicodeScalars.count
        let propre = !t.unicodeScalars.contains { $0.properties.generalCategory == .control }
        return (1...etiquetteMax).contains(n) && propre ? t : nil
    }

    public static func erreurDescription(_ description: String) -> String? {
        let n = longueur(description)
        if n == 0 { return "Décrivez en une phrase ce qui ne va pas." }
        if n > descriptionMax { return "Une description de \(descriptionMax) caractères au plus." }
        return nil
    }

    public static func erreurLieu(_ lieu: String) -> String? {
        let n = longueur(lieu)
        if n == 0 { return "Indiquez où se trouve le problème." }
        if n > lieuMax { return "Un lieu de \(lieuMax) caractères au plus." }
        return nil
    }

    /// Demande sur un bien scanné.
    public static func corpsBien(bienId: String, nature: String, urgence: String, description: String) -> SignalementMaterielBody {
        SignalementMaterielBody(bienId: bienId, nature: nature, urgence: urgence, description: net(description))
    }

    /// Demande sur un lieu (objet absent de l'inventaire : fuite, prise arrachée…).
    public static func corpsLieu(lieu: String, nature: String, urgence: String, description: String, salle: String? = nil) -> SignalementMaterielBody {
        let l = net(lieu)
        return SignalementMaterielBody(lieuLibelle: l.isEmpty ? nil : l, nature: nature, urgence: urgence, description: net(description), salleCode: salle)
    }

    /// Intention d'écriture : le même contenu, la même intention (clé d'idempotence gardée après un échec incertain).
    public static func intention(_ c: SignalementMaterielBody) -> String {
        "materiel:\(c.bienId ?? "")\u{1F}\(c.lieuLibelle ?? "")\u{1F}\(c.nature)\u{1F}\(c.urgence)\u{1F}\(c.description)\u{1F}\(c.salleCode ?? "")"
    }

    public static func libelleNature(_ n: String) -> String {
        switch n {
        case "panne": return "Panne"
        case "besoin": return "Besoin"
        case "securite": return "Risque de sécurité"
        default: return n
        }
    }

    public static func libelleUrgence(_ u: String) -> String {
        switch u {
        case "basse": return "Peut attendre"
        case "normale": return "Normale"
        case "haute": return "Urgente"
        default: return u
        }
    }

    public static func libelleEtatDemande(_ e: String) -> String {
        switch e {
        case "ouverte": return "Reçue, en attente"
        case "en_cours": return "En cours de traitement"
        case "resolue": return "Résolue"
        case "refusee": return "Refusée"
        default: return e
        }
    }

    public static func libelleEtatBien(_ e: String) -> String {
        switch e {
        case "en_service": return "En service"
        case "en_reparation": return "En réparation"
        case "perdu": return "Déclaré perdu"
        case "reforme": return "Réformé"
        default: return e
        }
    }

    public static func libelleCategorie(_ c: String) -> String {
        switch c {
        case "informatique": return "Informatique"
        case "audiovisuel": return "Audiovisuel"
        case "manuel": return "Manuel"
        case "cle": return "Clé"
        case "sport": return "Sport"
        case "laboratoire": return "Laboratoire"
        case "mobilier": return "Mobilier"
        case "autre": return "Autre"
        default: return c
        }
    }
}

// MARK: Appels

/// `GET /materiel/traitements` : une demande ouverte vue par qui la traite (l'agent : celles qu'on lui confie).
public struct TraitementMateriel: Decodable, Identifiable, Sendable {
    public let id: String
    public let ou: String
    public let description: String
    public let urgence: String
    public let enRetard: Bool
    public let affecteUserId: String?
    public let affecteNom: String?
    public let attenteMotif: String?
    public let tempsMinutes: Int?
    public let coutCentimes: Int64?
    public let transmiseA: String?

    /// La ligne entière est renvoyée : ce que le téléphone ne modifie pas est repris tel quel.
    public func corps(attente: String, temps: Int?) -> TraitementMaterielBody {
        TraitementMaterielBody(affecteUserId: affecteUserId, attenteMotif: attente.trimmingCharacters(in: .whitespacesAndNewlines), tempsMinutes: temps, coutCentimes: coutCentimes, transmiseA: transmiseA ?? "")
    }
}

public struct TraitementMaterielBody: Encodable, Sendable {
    public let affecteUserId: String?
    public let attenteMotif: String
    public let tempsMinutes: Int?
    public let coutCentimes: Int64?
    public let transmiseA: String
}

/// `GET /materiel/inventaires` (gestionnaire) : le premier peut être ouvert.
public struct InventaireMateriel: Decodable, Identifiable, Sendable {
    public let id: String
    public let libelle: String
    public let statut: String
    public let attendus: Int64
    public let pointes: Int64
}

struct PointageMaterielBody: Encodable { let etiquette: String }

public struct PointageMateriel: Decodable, Sendable {
    public let etiquette: String
    public let libelle: String
    public let deja: Bool
    public let aExaminer: Bool

    public var message: String {
        "\(etiquette) · \(libelle) : " + (aExaminer ? "pointé, mais noté perdu ou sorti : à examiner" : deja ? "déjà pointé" : "pointé")
    }
}

public extension ApiClient {
    func inventairesMateriel() async throws -> [InventaireMateriel] { try await get("/materiel/inventaires") }

    func pointerMateriel(_ inventaireId: String, _ etiquette: String, cle: String? = nil) async throws -> PointageMateriel {
        try decoder(try await envoyer("POST", "/materiel/inventaires/\(seg(inventaireId))/pointer", corps: try Self.encodeur.encode(PointageMaterielBody(etiquette: etiquette)), cle: cle))
    }

    func traitementsMateriel() async throws -> [TraitementMateriel] { try await get("/materiel/traitements") }

    func traiterDemandeMateriel(_ id: String, _ corps: TraitementMaterielBody, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/materiel/interventions/\(seg(id))/traitement", corps: try Self.encodeur.encode(corps), cle: cle)
    }

    /// Un bien inconnu de l'établissement répond 404 (le serveur ne distingue pas un autre établissement).
    func bienParEtiquette(_ etiquette: String) async throws -> BienScanne {
        try await get("/materiel/biens/scan?etiquette=\(q(etiquette))")
    }

    func signalerMateriel(_ corps: SignalementMaterielBody, cle: String? = nil) async throws -> DemandeMateriel {
        try decoder(try await envoyer("POST", "/materiel/interventions", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    /// « Toujours en panne » : rouvre une demande résolue (le serveur refuse au-delà de 30 jours).
    func rouvrirDemandeMateriel(id: String) async throws -> DemandeMateriel {
        try decoder(try await envoyer("POST", "/materiel/interventions/\(id)/reouverture", corps: Data("{}".utf8)))
    }

    /// Mes demandes (le serveur ne rend que celles du compte pour le personnel sans droit de gestion).
    func mesDemandesMateriel() async throws -> [DemandeMateriel] { try await get("/materiel/interventions") }
}
