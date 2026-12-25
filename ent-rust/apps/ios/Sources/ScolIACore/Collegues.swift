import Foundation

// Messagerie entre collègues (socle 16, MSG-134 ; R-M46), personnel seulement ; miroir de `Collegues.kt`.
// Sources : `ent-api/src/messagerie_collegues.rs` (préfixe `/messagerie/collegues`) et `ent-db/src/msg_col.rs`.
// Tables distinctes des fils avec les familles : élèves et familles n'y ont aucun chemin. Le serveur juge chaque geste.
// Aucune donnée gardée hors ligne.

public struct ColCollegue: Decodable, Identifiable, Hashable, Sendable {
    public let userId: String
    public let nom: String
    public let role: String
    public var id: String { userId }
}

/// `nature` : `direct` ou `salon` ; `visibilite` : `tous`, `prive` ou `role` ; `avis` : `tout` ou `rien`.
public struct ColConversation: Decodable, Identifiable, Hashable, Sendable {
    public let id: String
    public let nature: String
    public let nom: String
    public let description: String
    public let visibilite: String
    public let roleReserve: String?
    public let general: Bool
    public let dernierMessageLe: String
    public let dernierExtrait: String?
    public let nonLus: Int
    public let avis: String
    public let membre: Bool
    public let gerant: Bool
}

public struct ColMembre: Decodable, Identifiable, Sendable {
    public let userId: String
    public let nom: String
    public let role: String
    public let gerant: Bool
    public let luLe: String
    public var id: String { userId }
}

public struct ColDetail: Decodable, Sendable {
    public let conversation: ColConversation
    public let membres: [ColMembre]
    public let peutGerer: Bool
}

/// `etat` : `en_quarantaine` (analyse en cours), `saine`, `infectee` ou `rejetee`.
public struct ColPiece: Decodable, Identifiable, Equatable, Sendable {
    public let id: String
    public let messageId: String
    public let nom: String
    public let mime: String
    public let taille: Int
    public let etat: String
}

public struct ColMessage: Decodable, Identifiable, Equatable, Sendable {
    public let id: String
    public let auteurUserId: String
    public let auteurNom: String
    public var corps: String
    public let reponseA: String?
    public let creeLe: String
    public let modifieLe: String?
    public var retire: Bool
    public let deMoi: Bool
    public var pieces: [ColPiece]

    public init(id: String, auteurUserId: String, auteurNom: String, corps: String, reponseA: String? = nil, creeLe: String = "",
                modifieLe: String? = nil, retire: Bool = false, deMoi: Bool = false, pieces: [ColPiece] = []) {
        self.id = id; self.auteurUserId = auteurUserId; self.auteurNom = auteurNom; self.corps = corps; self.reponseA = reponseA
        self.creeLe = creeLe; self.modifieLe = modifieLe; self.retire = retire; self.deMoi = deMoi; self.pieces = pieces
    }
}

struct ColDirecteBody: Encodable { let userId: String }

public struct ColSalonBody: Encodable, Equatable, Sendable {
    public let nom: String
    public let description: String
    public let visibilite: String
    public let roleReserve: String?
    public let membres: [String]
}

/// `id` : choisi par l'appli, pour réessayer sans doublon.
public struct ColNouveauMessage: Encodable, Equatable, Sendable {
    public let id: String
    public let corps: String
    public let reponseA: String?
    public let avecPieces: Bool
    public init(id: String, corps: String, reponseA: String? = nil, avecPieces: Bool = false) {
        self.id = id; self.corps = corps; self.reponseA = reponseA; self.avecPieces = avecPieces
    }
}

public struct ColCree: Decodable, Sendable { public let id: String }

struct ColLuBody: Encodable { let messageId: String }
struct ColAvisBody: Encodable { let avis: String }
struct ColCorrectionBody: Encodable { let corps: String }
struct ColPieceBody: Encodable { let nom: String; let mime: String; let contenuBase64: String }

public enum Collegues {
    public static let declaration = DeclarationModule(.collegues) { $0.profil == .personnel }

    public static let corpsMax = 8_000
    public static let nomSalonMax = 80
    public static let descriptionMax = 500
    public static let pieceMaxOctets = 20 * 1024 * 1024
    public static let page = 50
    /// Intervalle de rafraîchissement d'un fil ouvert au premier plan.
    public static let rafraichirSecondes: UInt64 = 10

    public static let messageCoupure = "La connexion a échoué : le message n'est peut-être pas parti. Renvoyez-le sans le modifier : il ne sera pas envoyé deux fois."
    public static let pieceTropLourde = "Fichier trop lourd : 20 Mo au plus."
    public static let pieceIllisible = "Ce fichier n'a pas pu être lu."
    public static let pieceNonAffichable = "Ce format ne s'ouvre pas dans l'application : consultez-le sur le site."

    public static func libelleVisibilite(_ v: String) -> String {
        switch v {
        case "tous": return "Ouvert à tout le personnel"
        case "role": return "Réservé à mon rôle"
        default: return "Privé (membres choisis)"
        }
    }

    private static func net(_ s: String) -> String { s.trimmingCharacters(in: .whitespacesAndNewlines) }

    public static func erreurMessage(_ saisie: String, avecPiece: Bool) -> String? {
        let t = net(saisie)
        if t.isEmpty && !avecPiece { return "Écrivez votre message." }
        if t.unicodeScalars.count > corpsMax { return "Message de \(corpsMax) caractères au plus." }
        return nil
    }

    public static func erreurSalon(nom: String, description: String) -> String? {
        let n = net(nom)
        if n.isEmpty { return "Donnez un nom au salon." }
        if n.unicodeScalars.count > nomSalonMax { return "Nom de \(nomSalonMax) caractères au plus." }
        if net(description).unicodeScalars.count > descriptionMax { return "Description de \(descriptionMax) caractères au plus." }
        return nil
    }

    public static func corpsSalon(nom: String, description: String, visibilite: String, monRole: String, membres: [String]) -> ColSalonBody {
        ColSalonBody(nom: net(nom), description: net(description), visibilite: visibilite,
                     roleReserve: visibilite == "role" ? monRole : nil, membres: membres.sorted())
    }

    /// Même texte, même réponse, même pièce : même clé (et même identifiant de message) tant que l'issue est incertaine.
    public static func intentionEnvoi(conversation: String, corps: String, reponseA: String?, piece: String?) -> String {
        "collegues-envoi:\(conversation):\(reponseA ?? "")\u{1F}\(piece ?? "")\u{1F}\(net(corps))"
    }

    public static func libelleEtatPiece(_ etat: String) -> String? {
        switch etat {
        case "saine": return nil
        case "en_quarantaine": return "En cours d'analyse"
        case "infectee": return "Refusé par l'antivirus"
        default: return "Fichier refusé"
        }
    }

    public static func libelleTaille(_ octets: Int) -> String {
        if octets >= 1024 * 1024 {
            return String(format: "%.1f Mo", Double(octets) / (1024 * 1024)).replacingOccurrences(of: ".", with: ",")
        }
        return "\(max(1, octets / 1024)) Ko"
    }

    public static func detailConversation(_ c: ColConversation) -> String {
        [c.dernierExtrait, c.nature == "salon" ? "Salon" : nil].compactMap { $0 }.joined(separator: " · ")
    }

    public static func libelleNonLus(_ n: Int) -> String? { n <= 0 ? nil : (n == 1 ? "1 non lu" : "\(n) non lus") }

    /// `2026-12-24T09:05:00.123456Z` → `24/12 10:05` (heure locale) ; illisible : rendu tel quel.
    public static func quand(_ iso: String, fuseau: TimeZone = .current) -> String {
        // La fraction de seconde est retirée : inutile à l'affichage, et de longueur variable.
        let sansFraction = iso.replacingOccurrences(of: "\\.[0-9]+", with: "", options: .regularExpression)
        guard let d = ISO8601DateFormatter().date(from: sansFraction) else { return iso }
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = fuseau
        f.dateFormat = "dd/MM HH:mm"
        return f.string(from: d)
    }

    public static func citation(_ m: ColMessage) -> String {
        if m.retire { return "Message retiré" }
        return net(m.corps).isEmpty ? "Pièce jointe" : String(m.corps.prefix(80))
    }

    /// Fusionne la dernière page relue (du plus ancien au plus récent) avec l'historique affiché : les messages relus
    /// remplacent les leurs (correction, retrait, état des pièces). Une page pleine sans aucun message commun veut dire
    /// qu'il y a un trou : on repart de la page relue.
    public static func fusionner(_ affiches: [ColMessage], _ recents: [ColMessage], page: Int = Collegues.page) -> [ColMessage] {
        if recents.isEmpty { return recents }
        let ids = Set(recents.map(\.id))
        if !affiches.contains(where: { ids.contains($0.id) }) && recents.count >= page { return recents }
        return affiches.filter { !ids.contains($0.id) } + recents
    }
}

private let col = "/messagerie/collegues"

public extension ApiClient {
    func colAnnuaire(_ recherche: String = "") async throws -> [ColCollegue] {
        let t = recherche.trimmingCharacters(in: .whitespacesAndNewlines)
        return try await get("\(col)/annuaire" + (t.isEmpty ? "" : "?q=\(q(t))"))
    }

    func colConversations() async throws -> [ColConversation] { try await get("\(col)/conversations") }

    func colOuvrirDirecte(_ userId: String, cle: String? = nil) async throws -> ColConversation {
        try decoder(try await envoyer("POST", "\(col)/directes", corps: try Self.encodeur.encode(ColDirecteBody(userId: userId)), cle: cle))
    }

    func colCreerSalon(_ corps: ColSalonBody, cle: String? = nil) async throws -> ColConversation {
        try decoder(try await envoyer("POST", "\(col)/salons", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func colDetail(_ id: String) async throws -> ColDetail { try await get("\(col)/conversations/\(seg(id))") }

    func colMessages(_ id: String, avant: String? = nil, limite: Int = Collegues.page) async throws -> [ColMessage] {
        try await get("\(col)/conversations/\(seg(id))/messages?limite=\(limite)" + (avant.map { "&avant=\(q($0))" } ?? ""))
    }

    func colEcrire(_ conversation: String, _ corps: ColNouveauMessage, cle: String? = nil) async throws -> ColCree {
        try decoder(try await envoyer("POST", "\(col)/conversations/\(seg(conversation))/messages", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func colMarquerLu(_ conversation: String, messageId: String) async throws {
        _ = try await envoyer("POST", "\(col)/conversations/\(seg(conversation))/lu", corps: try Self.encodeur.encode(ColLuBody(messageId: messageId)))
    }

    func colReglerAvis(_ conversation: String, avis: String) async throws {
        _ = try await envoyer("PUT", "\(col)/conversations/\(seg(conversation))/avis", corps: try Self.encodeur.encode(ColAvisBody(avis: avis)))
    }

    /// Quitter un salon : retirer son propre identifiant.
    func colRetirerMembre(_ conversation: String, userId: String) async throws {
        _ = try await envoyer("DELETE", "\(col)/conversations/\(seg(conversation))/membres/\(seg(userId))", corps: nil)
    }

    func colCorriger(_ messageId: String, corps: String) async throws {
        let body = ColCorrectionBody(corps: corps.trimmingCharacters(in: .whitespacesAndNewlines))
        _ = try await envoyer("PUT", "\(col)/messages/\(seg(messageId))", corps: try Self.encodeur.encode(body))
    }

    func colRetirer(_ messageId: String) async throws {
        _ = try await envoyer("DELETE", "\(col)/messages/\(seg(messageId))", corps: nil)
    }

    func colJoindre(_ messageId: String, nom: String, mime: String, octets: Data, cle: String? = nil) async throws -> ColPiece {
        let body = ColPieceBody(nom: nom, mime: mime, contenuBase64: octets.base64EncodedString())
        return try decoder(try await envoyer("POST", "\(col)/messages/\(seg(messageId))/pieces", corps: try Self.encodeur.encode(body), cle: cle))
    }

    /// Octets en mémoire ; 409 tant que la pièce n'est pas `saine`.
    func colTelecharger(_ pieceId: String) async throws -> Data {
        try await envoyer("GET", "\(col)/pieces/\(seg(pieceId))", corps: nil)
    }
}

// MARK: - Module (registre)

extension Module {
    /// Messagerie entre membres du personnel.
    public static let collegues = Module(id: "collegues", titre: "Collègues", ordre: 95, symbole: "bubble.left.and.bubble.right")
}
