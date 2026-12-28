import Foundation

// « Je voudrais parler à quelqu'un » (socle 36, lot SO4, côté élève ; SOC-150, SOC-152, SOC-158, SOC-160), miroir de
// `ParlerQuelquun.kt`. Sources : `ent-db/src/suivi_so4.rs`, `ent-api/src/suivi_so4.rs` (`POST /suivi/demandes`,
// `GET /suivi/demandes/mes-demandes`, `GET /suivi/demandes/adultes`, `POST /suivi/rdv/{id}/reponse`). **Aucun motif exigé** ;
// le message est facultatif ; les parents ne sont pas prévenus. Le serveur juge qui voit quoi (R-SOC11). Rien en cache hors
// ligne. Le traitement côté professionnel reste sur le web.

public struct ReponseDemande: Decodable, Equatable, Sendable {
    public let le: String
    public let texte: String
    public init(le: String, texte: String) { self.le = le; self.texte = texte }
}

public struct RdvEleve: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let debut: String
    public let fin: String
    public let etat: String
    public init(id: String, debut: String, fin: String, etat: String) { self.id = id; self.debut = debut; self.fin = fin; self.etat = etat }
}

/// Une demande de l'élève, avec son statut, les réponses et les rendez-vous proposés.
public struct MaDemande: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let destinataireType: String
    public let pourCamarade: Bool
    public let le: String
    public let priseLe: String?
    public let clotureeLe: String?
    public let reponses: [ReponseDemande]
    public let rendezVous: [RdvEleve]
    public init(id: String, destinataireType: String, pourCamarade: Bool = false, le: String, priseLe: String? = nil, clotureeLe: String? = nil, reponses: [ReponseDemande] = [], rendezVous: [RdvEleve] = []) {
        self.id = id; self.destinataireType = destinataireType; self.pourCamarade = pourCamarade; self.le = le
        self.priseLe = priseLe; self.clotureeLe = clotureeLe; self.reponses = reponses; self.rendezVous = rendezVous
    }
    enum CodingKeys: String, CodingKey { case id, destinataireType, pourCamarade, le, priseLe, clotureeLe, reponses, rendezVous }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        destinataireType = try c.decode(String.self, forKey: .destinataireType)
        pourCamarade = try c.decodeIfPresent(Bool.self, forKey: .pourCamarade) ?? false
        le = try c.decode(String.self, forKey: .le)
        priseLe = try c.decodeIfPresent(String.self, forKey: .priseLe)
        clotureeLe = try c.decodeIfPresent(String.self, forKey: .clotureeLe)
        reponses = try c.decodeIfPresent([ReponseDemande].self, forKey: .reponses) ?? []
        rendezVous = try c.decodeIfPresent([RdvEleve].self, forKey: .rendezVous) ?? []
    }
}

/// Un adulte de confiance que l'élève peut choisir.
public struct AdulteProposable: Decodable, Equatable, Identifiable, Sendable {
    public let agentId: String
    public let nom: String
    public var id: String { agentId }
    public init(agentId: String, nom: String) { self.agentId = agentId; self.nom = nom }
}

/// Corps de `POST /suivi/demandes`.
public struct DemandeBody: Encodable, Equatable, Sendable {
    public let destinataireType: String
    public let destinataireAgentId: String?
    public let pourCamarade: Bool
    public let message: String?
}

public struct CreeSuivi: Decodable, Equatable, Sendable {
    public let id: String
}

struct ReponseRdvBody: Encodable, Sendable {
    let accepter: Bool
}

/// Un choix à deux champs (code, libellé) ; pour les numéros d'urgence, le code est le numéro.
public struct ChoixParler: Identifiable, Equatable, Sendable {
    public let code: String
    public let libelle: String
    public var id: String { code }
    init(_ code: String, _ libelle: String) { self.code = code; self.libelle = libelle }
}

public enum ParlerQuelquun {
    public static let messageMax = 5_000

    /// Réponse humaine préécrite affichée avant l'envoi (CSOC-28) : aucune analyse du contenu.
    public static let urgence: [ChoixParler] = [
        ChoixParler("15", "SAMU, si tu es en danger maintenant"),
        ChoixParler("3114", "Prévention du suicide (gratuit, 24 h sur 24)"),
        ChoixParler("3018", "Cyberharcèlement et violences numériques (gratuit)"),
    ]

    public static let confidentialite = "Tes parents ne sont pas prévenus de ta demande. Personne ne te demande de raison. Seule la personne à qui tu écris lit ton message."

    public static let destinataires: [ChoixParler] = [
        ChoixParler("psy", "La psychologue"),
        ChoixParler("social", "L'assistant social"),
        ChoixParler("infirmerie", "L'infirmerie"),
        ChoixParler("cpe", "La vie scolaire (CPE)"),
        ChoixParler("adulte_confiance", "Un adulte de confiance"),
    ]

    public static func libelleDestinataire(_ code: String) -> String {
        destinataires.first { $0.code == code }?.libelle ?? "Destinataire inconnu"
    }

    /// Les choix proposés : ceux de l'établissement (liste vide : inconnue, tous ; le serveur juge) ; l'adulte de
    /// confiance seulement si l'établissement en a désigné.
    public static func destinatairesProposes(avecAdultes: Bool, proposes: [String] = []) -> [ChoixParler] {
        destinataires.filter { (proposes.isEmpty || proposes.contains($0.code)) && (avecAdultes || $0.code != "adulte_confiance") }
    }

    private static func instant(_ iso: String) -> Date? {
        let avecFraction = ISO8601DateFormatter()
        avecFraction.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
        if let d = avecFraction.date(from: iso) { return d }
        let simple = ISO8601DateFormatter()
        simple.formatOptions = [.withInternetDateTime]
        return simple.date(from: iso)
    }

    public static func dateHeure(_ iso: String) -> String {
        guard let d = instant(iso) else { return iso }
        let f = DateFormatter()
        f.locale = Locale(identifier: "en_US_POSIX")
        f.timeZone = TimeZone(identifier: "Europe/Paris")
        f.dateFormat = "dd/MM/yyyy 'à' HH:mm"
        return f.string(from: d)
    }

    /// Aucun motif ; un adulte de confiance se choisit dans la liste ; message au plus 5 000 caractères. Renvoie l'erreur éventuelle.
    public static func erreur(destinataire: String, adulteChoisi: Bool, message: String) -> String? {
        if destinataire == "adulte_confiance" && !adulteChoisi { return "Choisis l'adulte de confiance dans la liste." }
        if message.trimmingCharacters(in: .whitespacesAndNewlines).count > messageMax { return "Le message est trop long." }
        return nil
    }

    public static func corps(destinataire: String, adulteId: String?, pourCamarade: Bool, message: String) -> DemandeBody {
        let m = message.trimmingCharacters(in: .whitespacesAndNewlines)
        return DemandeBody(
            destinataireType: destinataire,
            destinataireAgentId: destinataire == "adulte_confiance" ? adulteId : nil,
            pourCamarade: pourCamarade,
            message: m.isEmpty ? nil : m
        )
    }

    /// Clé d'idempotence : la même demande rejouée après une coupure ne crée pas de doublon.
    public static func intention(_ c: DemandeBody) -> String {
        "suivi-demande:\(c.destinataireType):\(c.destinataireAgentId ?? ""):\(c.pourCamarade):\(c.message ?? "")"
    }

    public static func statut(_ d: MaDemande) -> String {
        if d.clotureeLe != nil { return "Terminée" }
        if let p = d.priseLe { return "Lue le \(dateHeure(p))" }
        return "Envoyée, pas encore lue"
    }

    public static func titre(_ d: MaDemande) -> String {
        libelleDestinataire(d.destinataireType) + (d.pourCamarade ? " · pour un camarade" : "")
    }

    public static func libelleRdv(_ r: RdvEleve) -> String {
        "Rendez-vous le \(dateHeure(r.debut))" + (r.etat == "propose" ? " (à confirmer)" : " (confirmé)")
    }

    /// Seul un rendez-vous proposé se confirme ou se refuse.
    public static func repondable(_ r: RdvEleve) -> Bool { r.etat == "propose" }

    /// Les plus récentes d'abord.
    public static func ordonner(_ l: [MaDemande]) -> [MaDemande] { l.sorted { $0.le > $1.le } }
}

public extension ApiClient {
    func mesDemandesSuivi() async throws -> [MaDemande] { try await get("/suivi/demandes/mes-demandes") }
    func adultesDeConfiance() async throws -> [AdulteProposable] { try await get("/suivi/demandes/adultes") }
    /// Les destinataires que l'établissement propose.
    func destinatairesSuivi() async throws -> [String] { try await get("/suivi/demandes/destinataires") }

    func faireDemandeSuivi(_ corps: DemandeBody, cle: String? = nil) async throws -> CreeSuivi {
        try decoder(try await envoyer("POST", "/suivi/demandes", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    /// `POST /suivi/rdv/{id}/reponse` (204) : l'élève confirme ou refuse un rendez-vous proposé.
    func repondreRdvSuivi(_ id: String, accepter: Bool, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/suivi/rdv/\(seg(id))/reponse", corps: try Self.encodeur.encode(ReponseRdvBody(accepter: accepter)), cle: cle)
    }
}

// MARK: - Module (registre)

extension Module {
    /// « Parler à quelqu'un » (socle 36, SO4) : l'élève demande, sans motif, à parler à un adulte de l'établissement.
    public static let parler = Module(id: "parler", titre: "Parler à quelqu'un", ordre: 230, symbole: "bubble.left.and.bubble.right")
}

extension DeclarationModule {
    public static let parler = DeclarationModule(.parler) { $0.profil == .eleve && $0.aEtablissement("suivi.demande.emettre") }
}
