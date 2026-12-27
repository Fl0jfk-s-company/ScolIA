import Foundation

// Inclusion (socle 35, lot IN3), miroir mobile des routes de `inclusion_in3b.rs` : application et non-application des mesures en
// classe, signalements de la famille et de l'élève, traitement par le référent. Santé indirecte : jamais de cache hors ligne
// (préfixe `/inclusion/`), jamais dans les journaux. Le client n'affiche que ce que le serveur renvoie ; le serveur juge chaque appel.

public extension Module {
    static let inclusionMesures = Module(id: "inclusionMesures", titre: "Mesures en classe", ordre: 115, symbole: "checklist.checked")
}

/// `POST /inclusion/mesures/application` : `statut` `appliquee` ou `impossible` ; `motif` seulement pour `impossible`.
public struct NoterApplicationBody: Encodable, Equatable, Sendable {
    public let eleveId: String
    public let code: String
    public let statut: String
    public let motif: String?
    public init(eleveId: String, code: String, statut: String, motif: String? = nil) {
        self.eleveId = eleveId; self.code = code; self.statut = statut; self.motif = motif
    }
}

/// `POST /inclusion/mesures/signalements` : la famille ou l'élève signale qu'une mesure n'est pas appliquée.
public struct SignalerBody: Encodable, Equatable, Sendable {
    public let eleveId: String
    public let code: String
    public init(eleveId: String, code: String) { self.eleveId = eleveId; self.code = code }
}

/// `POST /inclusion/mesures/signalements/{id}/reponse` : `corrigee`, `expliquee` ou `sans_suite`.
public struct ReponseSignalementBody: Encodable, Equatable, Sendable {
    public let reponse: String
    public init(reponse: String) { self.reponse = reponse }
}

/// `GET /inclusion/mesures/non-lues` : une version de mesures en vigueur que personne n'a encore lue.
public struct VersionSansLecture: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { versionId }
    public let versionId: String
    public let eleveId: String
    public let nom: String
    public let prenom: String
    public let enVigueurDu: String
    public let jours: Int
    public let aRelancer: Bool
}

/// `GET /inclusion/mesures/application/synthese` : 30 derniers jours, par élève et par mesure.
public struct SyntheseApplication: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { eleveId + "\u{1F}" + code }
    public let eleveId: String
    public let nom: String
    public let prenom: String
    public let code: String
    public let libelle: String
    public let appliquees: Int
    public let impossibles: Int
}

/// `GET /inclusion/mesures/signalements` : signalement en attente, pour le référent (jamais le nom d'un professeur).
public struct SignalementVue: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let eleveId: String
    public let nom: String
    public let prenom: String
    public let code: String
    public let libelle: String
    public let origine: String
    public let signaleLe: String
}

/// `GET /inclusion/mesures/mes-signalements` : mes propres signalements et la réponse codée du référent.
public struct MonSignalement: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let code: String
    public let libelle: String
    /// Prénom de l'enfant concerné (famille de plusieurs enfants).
    public let prenom: String
    public let signaleLe: String
    public let traiteLe: String?
    public let reponse: String?

    enum CodingKeys: String, CodingKey { case id, code, libelle, prenom, signaleLe, traiteLe, reponse }

    /// `prenom` est facultatif à la lecture (vide si absent), comme sur Android.
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        code = try c.decode(String.self, forKey: .code)
        libelle = try c.decode(String.self, forKey: .libelle)
        prenom = try c.decodeIfPresent(String.self, forKey: .prenom) ?? ""
        signaleLe = try c.decode(String.self, forKey: .signaleLe)
        traiteLe = try c.decodeIfPresent(String.self, forKey: .traiteLe)
        reponse = try c.decodeIfPresent(String.self, forKey: .reponse)
    }
}

/// Un élève et les mesures que je peux marquer comme appliquées ou non en classe (élèves à aménagement et élèves accompagnés).
public struct CibleApplication: Equatable, Identifiable, Sendable {
    public var id: String { eleveId }
    public let eleveId: String
    public let nom: String
    public let prenom: String
    public let classe: String?
    public let mesures: [MesureServie]
}

public extension ApiClient {
    /// Professeur ou AESH : j'ai appliqué la mesure, ou je n'ai pas pu (motif codé). Réponse sans corps (204).
    func inclusionNoterApplication(_ corps: NoterApplicationBody, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/inclusion/mesures/application", corps: try Self.encodeur.encode(corps), cle: cle)
    }

    func inclusionSyntheseApplication() async throws -> [SyntheseApplication] { try await get("/inclusion/mesures/application/synthese") }

    func inclusionMesuresNonLues() async throws -> [VersionSansLecture] { try await get("/inclusion/mesures/non-lues") }

    func inclusionSignalements() async throws -> [SignalementVue] { try await get("/inclusion/mesures/signalements") }

    func inclusionSignaler(_ corps: SignalerBody, cle: String? = nil) async throws -> CreeBody {
        try decoder(try await envoyer("POST", "/inclusion/mesures/signalements", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func inclusionMesSignalements() async throws -> [MonSignalement] { try await get("/inclusion/mesures/mes-signalements") }

    /// Référent ou direction : réponse codée à un signalement. Réponse sans corps (204).
    func inclusionTraiterSignalement(_ id: String, _ corps: ReponseSignalementBody, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/inclusion/mesures/signalements/\(seg(id))/reponse", corps: try Self.encodeur.encode(corps), cle: cle)
    }
}

/// Logique d'écran pure du lot IN3. Aucune règle métier : le serveur valide.
public enum InclusionMesures {
    /// Famille et élève : signaler ; personnel : appliquer (droit de lecture des aménagements, ou AESH déjà visible via « Mes élèves »)
    /// et suivi du référent. Le serveur juge élève par élève.
    public static let declaration = DeclarationModule(.inclusionMesures) { c in
        switch c.profil {
        case .eleve, .famille: return true
        case .personnel: return c.a(InclusionReunions.actionAmenagementsLire) || c.a(InclusionMesures.actionGestion)
        }
    }

    /// Droit qui ouvre les vues du référent (synthèse, non lues, signalements) ; le serveur reste juge.
    public static let actionGestion = "accompagnement.gerer"

    public static let statuts = ["appliquee", "impossible"]
    public static let motifs = ["materiel", "temps", "absence_accompagnant", "autre"]
    public static let reponses = ["corrigee", "expliquee", "sans_suite"]

    /// Après une erreur de transport l'issue est incertaine : on invite à vérifier avant de recommencer.
    public static let messageCoupure = "La connexion a échoué : l'envoi n'est peut-être pas parti. Rouvrez l'écran pour le vérifier avant de recommencer."
    public static let refusGenerique = "Information non disponible."

    public static func libelleStatut(_ statut: String) -> String {
        switch statut {
        case "appliquee": return "Appliquée"
        case "impossible": return "Impossible à appliquer"
        default: return statut
        }
    }

    public static func libelleMotif(_ motif: String) -> String {
        switch motif {
        case "materiel": return "Matériel manquant"
        case "temps": return "Manque de temps"
        case "absence_accompagnant": return "Accompagnant absent"
        case "autre": return "Autre raison"
        default: return motif
        }
    }

    public static func libelleReponse(_ reponse: String) -> String {
        switch reponse {
        case "corrigee": return "Corrigé"
        case "expliquee": return "Expliqué"
        case "sans_suite": return "Classé sans suite"
        default: return reponse
        }
    }

    public static func libelleOrigine(_ origine: String) -> String {
        switch origine {
        case "famille": return "Famille"
        case "eleve": return "Élève"
        default: return origine
        }
    }

    /// Corps tel que le serveur le recevra : le motif n'est joint que pour « impossible ».
    public static func corpsApplication(eleveId: String, code: String, statut: String, motif: String?) -> NoterApplicationBody {
        NoterApplicationBody(eleveId: eleveId, code: code, statut: statut, motif: statut == "impossible" ? motif : nil)
    }

    /// `nil` : recevable. Le serveur reste juge (il refuse aussi un motif sur une mesure appliquée).
    public static func erreurApplication(statut: String, motif: String?) -> String? {
        if !statuts.contains(statut) { return "Choisissez : appliquée ou impossible." }
        if statut == "impossible" && !(motif.map { motifs.contains($0) } ?? false) { return "Indiquez pourquoi la mesure n'a pas pu être appliquée." }
        return nil
    }

    public static func intentionApplication(_ c: NoterApplicationBody) -> String {
        "mesure-application:\(c.eleveId)\u{1F}\(c.code)\u{1F}\(c.statut)\u{1F}\(c.motif ?? "")"
    }

    public static func intentionSignalement(_ c: SignalerBody) -> String { "mesure-signalement:\(c.eleveId)\u{1F}\(c.code)" }

    public static func intentionReponse(_ id: String, _ c: ReponseSignalementBody) -> String { "mesure-reponse:\(id)\u{1F}\(c.reponse)" }

    /// Fusionne la liste des élèves à aménagement et celle des élèves accompagnés : un élève, ses mesures sans doublon de code,
    /// triés par nom puis prénom. Un élève sans mesure n'est pas proposé (rien à marquer).
    public static func cibles(amenages: [EleveAmenage], accompagnes: [MonAccompagne]) -> [CibleApplication] {
        var ordre: [String] = []
        var infos: [String: (nom: String, prenom: String, classe: String?)] = [:]
        var mesures: [String: [MesureServie]] = [:]
        func ajouter(_ eleveId: String, _ nom: String, _ prenom: String, _ classe: String?, _ liste: [MesureServie]) {
            if infos[eleveId] == nil {
                ordre.append(eleveId)
                infos[eleveId] = (nom: nom, prenom: prenom, classe: classe)
                mesures[eleveId] = []
            } else if infos[eleveId]?.classe == nil, let classe {
                infos[eleveId] = (nom: nom, prenom: prenom, classe: classe)
            }
            for m in liste where !(mesures[eleveId] ?? []).contains(where: { $0.code == m.code }) {
                mesures[eleveId, default: []].append(m)
            }
        }
        for e in amenages { ajouter(e.eleveId, e.nom, e.prenom, e.classe, e.mesures) }
        for a in accompagnes { ajouter(a.eleveId, a.nom, a.prenom, nil, a.mesures) }
        let liste: [CibleApplication] = ordre.compactMap { id in
            guard let i = infos[id], let m = mesures[id], !m.isEmpty else { return nil }
            return CibleApplication(eleveId: id, nom: i.nom, prenom: i.prenom, classe: i.classe, mesures: m)
        }
        return liste.sorted { ($0.nom.lowercased(), $0.prenom.lowercased()) < ($1.nom.lowercased(), $1.prenom.lowercased()) }
    }

    public static func nomComplet(prenom: String, nom: String) -> String { "\(prenom) \(nom)" }

    /// « Jamais lues depuis 9 jours (à relancer) ».
    public static func libelleRelance(_ v: VersionSansLecture) -> String {
        let base = v.jours <= 1 ? "En vigueur depuis \(v.jours) jour, jamais lues" : "En vigueur depuis \(v.jours) jours, jamais lues"
        return v.aRelancer ? base + " : à relancer" : base
    }

    public static func libelleSynthese(_ s: SyntheseApplication) -> String {
        let a = s.appliquees <= 1 ? "\(s.appliquees) application" : "\(s.appliquees) applications"
        let i = s.impossibles <= 1 ? "\(s.impossibles) impossible" : "\(s.impossibles) impossibles"
        return "\(a), \(i) sur 30 jours"
    }

    /// Mon signalement : en attente, ou la réponse codée du référent.
    public static func etatSignalement(_ s: MonSignalement) -> String {
        guard s.traiteLe != nil else { return "En attente de réponse" }
        return s.reponse.map(libelleReponse) ?? "Traité"
    }
}
