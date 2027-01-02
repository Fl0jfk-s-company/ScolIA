import Foundation

// CDI : mes prêts, réservations, prolongation (socle 45, lot BIB3), miroir de `Cdi.kt`. L'emprunteur est toujours celui
// de la session (R-CDI1) ; la famille voit des nombres et une échéance, jamais un titre (R-CDI3). Le comptoir reste sur
// le web. Rien n'est gardé hors ligne (`/cdi/`).

public struct PretCdi: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let titre: String?
    public let codeBarres: String
    /// Date `AAAA-MM-JJ`.
    public let echeance: String
    public let prolongations: Int
    public let enRetard: Bool

    enum CodingKeys: String, CodingKey { case id, titre, codeBarres, echeance, prolongations, enRetard }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        titre = try c.decodeIfPresent(String.self, forKey: .titre)
        codeBarres = try c.decodeIfPresent(String.self, forKey: .codeBarres) ?? ""
        echeance = try c.decode(String.self, forKey: .echeance)
        prolongations = try c.decodeIfPresent(Int.self, forKey: .prolongations) ?? 0
        enRetard = try c.decodeIfPresent(Bool.self, forKey: .enRetard) ?? false
    }
}

public struct ReservationCdi: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let noticeId: String
    public let titre: String?
    /// `en_attente` ou `disponible`.
    public let etat: String
    public let rang: Int64?
    public let expireLe: String?

    enum CodingKeys: String, CodingKey { case id, noticeId, titre, etat, rang, expireLe }
}

/// `GET /cdi/moi/prets`.
public struct MesPretsCdi: Decodable, Equatable, Sendable {
    public let prets: [PretCdi]
    public let reservations: [ReservationCdi]

    enum CodingKeys: String, CodingKey { case prets, reservations }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        prets = try c.decodeIfPresent([PretCdi].self, forKey: .prets) ?? []
        reservations = try c.decodeIfPresent([ReservationCdi].self, forKey: .reservations) ?? []
    }
}

/// `GET /cdi/enfants/{eleve_id}/prets` : des nombres et une échéance, aucun titre.
public struct PretsEnfantCdi: Decodable, Equatable, Sendable {
    public let enCours: Int64
    public let enRetard: Int64
    public let prochaineEcheance: String?

    enum CodingKeys: String, CodingKey { case enCours, enRetard, prochaineEcheance }

    public init(enCours: Int64 = 0, enRetard: Int64 = 0, prochaineEcheance: String? = nil) {
        self.enCours = enCours
        self.enRetard = enRetard
        self.prochaineEcheance = prochaineEcheance
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        enCours = try c.decodeIfPresent(Int64.self, forKey: .enCours) ?? 0
        enRetard = try c.decodeIfPresent(Int64.self, forKey: .enRetard) ?? 0
        prochaineEcheance = try c.decodeIfPresent(String.self, forKey: .prochaineEcheance)
    }
}

public struct AuteurCdi: Decodable, Equatable, Sendable {
    public let nom: String
    public let prenom: String?
}

/// `GET /cdi/notices?q=` : une notice du catalogue, avec la disponibilité des exemplaires.
public struct NoticeCdi: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let titre: String
    public let sousTitre: String?
    public let auteurs: [AuteurCdi]
    public let exemplaires: Int64
    public let disponibles: Int64

    enum CodingKeys: String, CodingKey { case id, titre, sousTitre, auteurs, exemplaires, disponibles }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        titre = try c.decode(String.self, forKey: .titre)
        sousTitre = try c.decodeIfPresent(String.self, forKey: .sousTitre)
        auteurs = try c.decodeIfPresent([AuteurCdi].self, forKey: .auteurs) ?? []
        exemplaires = try c.decodeIfPresent(Int64.self, forKey: .exemplaires) ?? 0
        disponibles = try c.decodeIfPresent(Int64.self, forKey: .disponibles) ?? 0
    }
}

struct ReserverCdiBody: Encodable { let noticeId: String }

public struct RessourceCdi: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let titre: String
    public let adresse: String
}

/// Règlement et liens utiles du CDI.
public struct InfosCdi: Decodable, Equatable, Sendable {
    public let reglement: String
    public let ressources: [RessourceCdi]
}

public struct ReglagePretMobileCdi: Decodable, Equatable, Sendable { public let pretMobile: Bool }

/// Une demande de prêt faite au téléphone, en attente du comptoir ou refusée.
public struct DemandePretCdi: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let titre: String
    public let etat: String
    public let motifRefus: String?
}

struct DemanderPretCdiBody: Encodable { let codeBarres: String }

/// CDI-195 : un créneau réservable, et ma place s'il y en a une.
public struct PlaceCdi: Decodable, Equatable, Sendable {
    public let jour: String
    public let debut: String
    public let fin: String
    public let restantes: Int
    public let empechement: String?
    public let maVenue: String?

    public var jourEtHeure: String { "\(jour) \(debut)" }
}

struct ReserverPlaceCdiBody: Encodable {
    let jour: String
    let debut: String
    let fin: String
}

/// Manuels scolaires d'un élève : ses exemplaires, et la réception à confirmer s'il y en a une demandée.
public struct ManuelCdi: Decodable, Equatable, Sendable {
    public let titre: String
    public let codeBarres: String
}

public struct AccuseManuelsCdi: Decodable, Equatable, Sendable {
    public let id: String
    public let liste: [String]
    public let demandeLe: String
    public let accuseLe: String?
}

/// `GET /cdi/moi/manuels` et `GET /cdi/enfants/{eleve_id}/manuels`.
public struct ManuelsEleveCdi: Decodable, Equatable, Sendable {
    public let manuels: [ManuelCdi]
    public let accuse: AccuseManuelsCdi?
}

public extension Module {
    static let cdi = Module(id: "cdi", titre: "CDI", ordre: 185, symbole: "books.vertical")
}

public extension ApiClient {
    func mesPretsCdi() async throws -> MesPretsCdi { try await get("/cdi/moi/prets") }

    func pretsEnfantCdi(_ eleveId: String) async throws -> PretsEnfantCdi { try await get("/cdi/enfants/\(seg(eleveId))/prets") }

    /// Titres en retard de plus de trois semaines, seulement avant 15 ans et si l'établissement l'a réglé (le serveur décide).
    func titresEnRetardCdi(_ eleveId: String) async throws -> [String] { try await get("/cdi/enfants/\(seg(eleveId))/retards") }

    /// Le parent demande les titres empruntés : le documentaliste répond par la messagerie.
    func demanderTitresCdi(_ eleveId: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/cdi/enfants/\(seg(eleveId))/titres/demande", corps: nil, cle: cle)
    }

    func mesManuelsCdi() async throws -> ManuelsEleveCdi { try await get("/cdi/moi/manuels") }

    func manuelsEnfantCdi(_ eleveId: String) async throws -> ManuelsEleveCdi { try await get("/cdi/enfants/\(seg(eleveId))/manuels") }

    /// « J'ai bien reçu ces manuels » : par l'élève ou un titulaire de l'autorité parentale.
    func accuserManuelsCdi(_ accuseId: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/cdi/manuels/accuses/\(seg(accuseId))/confirmation", corps: nil, cle: cle)
    }

    func chercherNoticesCdi(_ texte: String) async throws -> [NoticeCdi] { try await get("/cdi/notices?q=\(q(texte))&limite=20") }

    func placesCdi() async throws -> [PlaceCdi] { try await get("/cdi/moi/places") }

    func reserverPlaceCdi(_ p: PlaceCdi, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/cdi/moi/places", corps: try Self.encodeur.encode(ReserverPlaceCdiBody(jour: p.jour, debut: p.debut, fin: p.fin)), cle: cle)
    }

    func annulerPlaceCdi(_ venueId: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/cdi/moi/places/\(seg(venueId))/annulation", corps: Data("{}".utf8), cle: cle)
    }

    func infosCdi() async throws -> InfosCdi { try await get("/cdi/infos") }

    func reglagePretMobileCdi() async throws -> ReglagePretMobileCdi { try await get("/cdi/pret-mobile") }

    func mesDemandesPretCdi() async throws -> [DemandePretCdi] { try await get("/cdi/moi/demandes-pret") }

    func demanderPretCdi(_ code: String, cle: String? = nil) async throws -> DemandePretCdi {
        try decoder(try await envoyer("POST", "/cdi/moi/demandes-pret", corps: try Self.encodeur.encode(DemanderPretCdiBody(codeBarres: code)), cle: cle))
    }

    func prolongerPretCdi(_ pretId: String, cle: String? = nil) async throws -> PretCdi {
        try decoder(try await envoyer("POST", "/cdi/moi/prets/\(seg(pretId))/prolongation", corps: Data("{}".utf8), cle: cle))
    }

    func reserverNoticeCdi(_ noticeId: String, cle: String? = nil) async throws -> ReservationCdi {
        try decoder(try await envoyer("POST", "/cdi/moi/reservations", corps: try Self.encodeur.encode(ReserverCdiBody(noticeId: noticeId)), cle: cle))
    }

    func annulerReservationCdi(_ reservationId: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/cdi/moi/reservations/\(seg(reservationId))/annulation", corps: Data("{}".utf8), cle: cle)
    }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur décide (maximum, retards, file).
public enum Cdi {
    public static let prefixeChemins = "/cdi/"

    public static let declaration = DeclarationModule(.cdi) { c in c.profil == .eleve || c.profil == .famille }

    public static func jour(_ iso: String) -> String {
        iso.count >= 10 ? "\(iso.dropFirst(8).prefix(2))/\(iso.dropFirst(5).prefix(2))/\(iso.prefix(4))" : iso
    }

    public static func libellePret(_ p: PretCdi) -> String {
        let t = (p.titre?.isEmpty == false ? p.titre! : "Document")
        return p.enRetard ? "\(t) (en retard)" : t
    }

    public static func libelleEcheance(_ p: PretCdi) -> String {
        "à rendre le \(jour(p.echeance))" + (p.prolongations > 0 ? " · prolongé \(p.prolongations) fois" : "")
    }

    public static func libelleReservation(_ r: ReservationCdi) -> String {
        switch r.etat {
        case "disponible": return "Disponible" + (r.expireLe.map { " jusqu'au \(jour($0))" } ?? "")
        case "en_attente": return "En attente" + (r.rang.map { " · rang \($0)" } ?? "")
        default: return r.etat
        }
    }

    /// Les prêts en retard d'abord, puis par échéance.
    public static func pretsTries(_ l: [PretCdi]) -> [PretCdi] {
        l.sorted { a, b in a.enRetard != b.enRetard ? a.enRetard : a.echeance < b.echeance }
    }

    public static func libelleDisponibilite(_ n: NoticeCdi) -> String {
        if n.exemplaires == 0 { return "Aucun exemplaire" }
        if n.disponibles > 0 { return "\(n.disponibles) disponible\(n.disponibles > 1 ? "s" : "") sur \(n.exemplaires)" }
        return "Tout est sorti : tu peux réserver"
    }

    /// Une réservation n'a de sens que si tous les exemplaires sont sortis (le serveur refuse sinon).
    public static func reservable(_ n: NoticeCdi) -> Bool { n.exemplaires > 0 && n.disponibles == 0 }

    public static let phraseViePrivee =
        "Pour sa vie privée, le titre des documents empruntés par votre enfant n'est pas affiché, sauf, avant 15 ans, après un long retard."

    public static func libelleFamille(_ p: PretsEnfantCdi) -> String {
        if p.enCours == 0 { return "Aucun prêt en cours" }
        let s = p.enCours > 1 ? "s" : ""
        return p.enRetard > 0 ? "\(p.enCours) prêt\(s) en cours, dont \(p.enRetard) en retard" : "\(p.enCours) prêt\(s) en cours"
    }

    public static func libelleDemande(_ d: DemandePretCdi) -> String {
        switch d.etat {
        case "en_attente": return "En attente de validation au comptoir"
        case "refusee": return "Refusée" + (d.motifRefus.map { " : \($0)" } ?? "")
        default: return d.etat
        }
    }

    public static func libellePlace(_ p: PlaceCdi) -> String { "\(jour(p.jour)) de \(p.debut.prefix(5)) à \(p.fin.prefix(5))" }

    public static func detailPlace(_ p: PlaceCdi) -> String {
        if p.maVenue != nil { return "Réservée" }
        if let e = p.empechement { return e }
        return "\(p.restantes) place\(p.restantes > 1 ? "s" : "")"
    }

    public static func intentionPlace(_ p: PlaceCdi) -> String { "cdi-place:\(p.jour):\(p.debut)" }

    public static func intentionManuels(_ accuseId: String) -> String { "cdi-manuels:\(accuseId)" }

    public static func phraseAccuse(_ a: AccuseManuelsCdi) -> String {
        if let le = a.accuseLe { return "Réception confirmée le \(jour(le))" }
        return "Le CDI attend votre confirmation depuis le \(jour(a.demandeLe))."
    }

    public static func intentionDemande(_ code: String) -> String { "cdi-demande:\(code)" }
    public static func intentionProlongation(_ pretId: String) -> String { "cdi-prolonge:\(pretId)" }
    public static func intentionReservation(_ noticeId: String) -> String { "cdi-reserve:\(noticeId)" }
    public static func intentionAnnulation(_ reservationId: String) -> String { "cdi-annule:\(reservationId)" }
}
