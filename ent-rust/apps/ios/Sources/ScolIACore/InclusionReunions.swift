import Foundation

// Inclusion (socle 35, lots IN5a et IN5b), miroir mobile des routes de `inclusion_in5a.rs` et `inclusion_in5b.rs` : réunions d'équipe
// (planifier, reporter, annuler, convoquer, tenir, compte rendu, diffusion du relevé) et bilans des professeurs avant la réunion.
// « Mes convocations » de la famille et de l'élève est dans `InclusionIn10b.swift`. Santé indirecte : jamais de cache hors ligne
// (préfixe `/inclusion/`), jamais dans les journaux, le compte rendu n'est jamais copié ailleurs que dans l'écran.

public extension Module {
    static let inclusionReunions = Module(id: "inclusionReunions", titre: "Réunions et bilans", ordre: 117, symbole: "person.3.sequence")
}

/// Un convoqué : `libelle` est le nom d'un agent ou d'un intervenant extérieur, absent pour la famille et l'élève.
public struct ConvoqueVue: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let qualite: String
    public let libelle: String?
    public let present: Bool?
}

/// `GET /inclusion/reunions?eleve=` : une réunion, ses convoqués et son relevé codé de décisions.
public struct ReunionVue: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let eleveId: String
    public let nom: String
    public let prenom: String
    public let nature: String
    public let jour: String
    public let heure: String?
    public let lieu: String?
    public let statut: String
    public let annuleeMotif: String?
    public let reports: Int
    public let diffuseLe: String?
    public let convoques: [ConvoqueVue]
    public let decisions: [DecisionConvocation]
}

public struct CompteRenduVue: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let le: String
    public let texte: String
}

/// `avertissement` : le texte ressemble à un diagnostic ; rien n'est refusé, la personne est seulement prévenue.
public struct CompteRenduAjoute: Decodable, Equatable, Sendable {
    public let id: String
    public let avertissement: Bool
}

public struct BilanDemande: Decodable, Equatable, Sendable {
    public let reunionId: String
    public let limite: String?
}

public struct BilanVue: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let auteur: String
    public let matiere: String
    public let texte: String
    public let le: String
}

public struct BilansReunion: Decodable, Equatable, Sendable {
    public let demande: BilanDemande?
    public let bilans: [BilanVue]
    public init(demande: BilanDemande? = nil, bilans: [BilanVue] = []) { self.demande = demande; self.bilans = bilans }
}

/// `GET /inclusion/mes-bilans-a-rediger` : un bilan qu'on me demande avant une réunion.
public struct BilanARediger: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { reunionId }
    public let reunionId: String
    public let eleveId: String
    public let nom: String
    public let prenom: String
    public let jour: String
    public let limite: String?
    public let dejaRediges: [String]
}

/// `POST /inclusion/reunions` : `jour` `AAAA-MM-JJ`, `heure` `HH:MM:SS`.
public struct PlanifierBody: Encodable, Equatable, Sendable {
    public let eleveId: String
    public let nature: String
    public let jour: String
    public let heure: String?
    public let lieu: String?
    public init(eleveId: String, nature: String, jour: String, heure: String? = nil, lieu: String? = nil) {
        self.eleveId = eleveId; self.nature = nature; self.jour = jour; self.heure = heure; self.lieu = lieu
    }
}

public struct ReporterBody: Encodable, Equatable, Sendable {
    public let jour: String
    public let heure: String?
    public init(jour: String, heure: String? = nil) { self.jour = jour; self.heure = heure }
}

public struct AnnulerBody: Encodable, Equatable, Sendable {
    public let motif: String
    public init(motif: String) { self.motif = motif }
}

/// Personnel : `agentId` (agent avec compte) ou `nomExterne` (intervenant sans compte), jamais les deux. Famille et élève : un compte
/// (`userId`), que le mobile ne sait pas choisir : leur convocation reste sur le web.
public struct ConvoquerBody: Encodable, Equatable, Sendable {
    public let qualite: String
    public let agentId: String?
    public let nomExterne: String?
    public init(qualite: String, agentId: String? = nil, nomExterne: String? = nil) {
        self.qualite = qualite; self.agentId = agentId; self.nomExterne = nomExterne
    }
}

public struct PresenceBody: Encodable, Equatable, Sendable {
    public let participantId: String
    public let present: Bool
    public init(participantId: String, present: Bool) { self.participantId = participantId; self.present = present }
}

/// Décision codée sans mesure (`demande_mdph`, `orientation`, `autre`) ; les décisions qui ajoutent ou retirent une mesure du
/// catalogue restent sur le web (le mobile n'a pas le catalogue).
public struct DecisionReunionBody: Encodable, Equatable, Sendable {
    public let decision: String
    public let mesureCode: String?
    public init(decision: String, mesureCode: String? = nil) { self.decision = decision; self.mesureCode = mesureCode }
}

public struct TenirBody: Encodable, Equatable, Sendable {
    public let presences: [PresenceBody]
    public let decisions: [DecisionReunionBody]
    public init(presences: [PresenceBody], decisions: [DecisionReunionBody]) { self.presences = presences; self.decisions = decisions }
}

public struct CompteRenduBody: Encodable, Equatable, Sendable {
    public let texte: String
    public init(texte: String) { self.texte = texte }
}

public struct DemanderBilansBody: Encodable, Equatable, Sendable {
    public let limite: String?
    public init(limite: String? = nil) { self.limite = limite }
}

public struct NouveauBilanBody: Encodable, Equatable, Sendable {
    public let matiere: String
    public let texte: String
    public init(matiere: String, texte: String) { self.matiere = matiere; self.texte = texte }
}

public extension ApiClient {
    /// Historique des réunions d'un élève (lecture tracée par élève : jamais de rafraîchissement automatique).
    func inclusionReunions(eleve: String) async throws -> [ReunionVue] { try await get("/inclusion/reunions?eleve=\(q(eleve))") }

    func inclusionPlanifier(_ corps: PlanifierBody, cle: String? = nil) async throws -> ReunionVue {
        try decoder(try await envoyer("POST", "/inclusion/reunions", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func inclusionReporter(_ id: String, _ corps: ReporterBody, cle: String? = nil) async throws -> ReunionVue {
        try decoder(try await envoyer("POST", "/inclusion/reunions/\(seg(id))/report", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    /// Réponse sans corps (204).
    func inclusionAnnuler(_ id: String, _ corps: AnnulerBody, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/inclusion/reunions/\(seg(id))/annulation", corps: try Self.encodeur.encode(corps), cle: cle)
    }

    func inclusionConvoquer(_ id: String, _ corps: ConvoquerBody, cle: String? = nil) async throws -> ReunionVue {
        try decoder(try await envoyer("POST", "/inclusion/reunions/\(seg(id))/convoques", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    /// Réponse sans corps (204).
    func inclusionDeconvoquer(_ id: String, participant: String, cle: String? = nil) async throws {
        _ = try await envoyer("DELETE", "/inclusion/reunions/\(seg(id))/convoques/\(seg(participant))", corps: nil, cle: cle)
    }

    func inclusionTenir(_ id: String, _ corps: TenirBody, cle: String? = nil) async throws -> ReunionVue {
        try decoder(try await envoyer("POST", "/inclusion/reunions/\(seg(id))/tenue", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func inclusionComptesRendus(_ id: String) async throws -> [CompteRenduVue] { try await get("/inclusion/reunions/\(seg(id))/comptes-rendus") }

    func inclusionAjouterCompteRendu(_ id: String, _ corps: CompteRenduBody, cle: String? = nil) async throws -> CompteRenduAjoute {
        try decoder(try await envoyer("POST", "/inclusion/reunions/\(seg(id))/comptes-rendus", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    /// Diffuse le relevé codé aux convoqués (jamais le compte rendu). Réponse sans corps (204).
    func inclusionDiffuser(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/inclusion/reunions/\(seg(id))/diffusion", corps: Data("{}".utf8), cle: cle)
    }

    func inclusionBilans(_ id: String) async throws -> BilansReunion { try await get("/inclusion/reunions/\(seg(id))/bilans") }

    func inclusionDemanderBilans(_ id: String, _ corps: DemanderBilansBody, cle: String? = nil) async throws -> BilanDemande {
        try decoder(try await envoyer("POST", "/inclusion/reunions/\(seg(id))/bilans/demande", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func inclusionSaisirBilan(_ id: String, _ corps: NouveauBilanBody, cle: String? = nil) async throws -> CreeBody {
        try decoder(try await envoyer("POST", "/inclusion/reunions/\(seg(id))/bilans", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func inclusionMesBilansARediger() async throws -> [BilanARediger] { try await get("/inclusion/mes-bilans-a-rediger") }
}

/// Logique d'écran pure des lots IN5a et IN5b. Aucune règle métier : le serveur valide.
public enum InclusionReunions {
    /// Droit de lecture des aménagements (portée « mes classes ») ; sert à proposer le module « Mesures en classe ».
    public static let actionAmenagementsLire = InclusionIn10b.actionListeProfesseur

    /// Direction et référent (gestion), professeurs (bilans à rédiger). Le serveur reste juge.
    public static let declaration = DeclarationModule(.inclusionReunions) { c in
        c.profil == .personnel && (c.a(InclusionReunions.actionGestion))
    }

    /// Droit qui ouvre la gestion des réunions ; le serveur reste juge (un référent sans ce droit est aussi accepté).
    public static let actionGestion = "accompagnement.gerer"

    public static let natures = ["equipe_educative", "ess", "suivi", "bilan"]
    /// Qualités qu'on peut convoquer depuis le mobile (personnel et intervenants extérieurs).
    public static let qualitesPersonnel = ["enseignant_referent", "professeur", "aesh", "cpe", "infirmiere", "psychologue", "direction", "autre"]
    public static let motifsAnnulation = ["indisponibilite", "famille_absente", "sans_objet", "autre"]
    /// Décisions sans mesure du catalogue.
    public static let decisionsSansMesure = ["demande_mdph", "orientation", "autre"]
    public static let compteRenduMax = 4000
    public static let bilanMax = 4000
    public static let matiereMax = 80
    public static let lieuMax = 120
    public static let nomExterneMax = 80
    public static let messageCoupure = "La connexion a échoué : l'envoi n'est peut-être pas parti. Rouvrez la réunion pour le vérifier avant de recommencer."
    public static let mentionAvertissement = "Ce texte ressemble à un diagnostic : le compte rendu est enregistré, mais relisez-le. Un diagnostic n'a pas sa place ici."

    public static func libelleNature(_ nature: String) -> String { InclusionIn10b.libelleNature(nature) }
    public static func libelleStatut(_ statut: String) -> String { InclusionIn10b.libelleStatut(statut) }

    public static func libelleQualite(_ qualite: String) -> String {
        switch qualite {
        case "famille": return "Responsable légal"
        case "eleve": return "Élève"
        case "enseignant_referent": return "Enseignant référent"
        case "professeur": return "Professeur"
        case "aesh": return "AESH"
        case "cpe": return "CPE"
        case "infirmiere": return "Infirmerie"
        case "psychologue": return "Psychologue"
        case "direction": return "Direction"
        case "autre": return "Autre"
        default: return qualite
        }
    }

    public static func libelleMotifAnnulation(_ motif: String) -> String {
        switch motif {
        case "indisponibilite": return "Indisponibilité"
        case "famille_absente": return "Famille absente"
        case "sans_objet": return "Réunion sans objet"
        case "autre": return "Autre raison"
        default: return motif
        }
    }

    public static func libelleDecision(_ d: DecisionConvocation) -> String { InclusionIn10b.libelleDecision(d) }

    /// « 12/01/2027 à 14 h 30 — Salle 12 ».
    public static func quand(_ r: ReunionVue, dateFr: (String) -> String) -> String {
        let t = dateFr(r.jour) + (r.heure.map { " à \(Inclusion.heure($0))" } ?? "")
        guard let l = r.lieu, !l.isEmpty else { return t }
        return t + " — " + l
    }

    /// Une réunion planifiée est la seule qu'on reporte, annule, convoque ou tient ; le serveur reste juge.
    public static func modifiable(_ r: ReunionVue) -> Bool { r.statut == "planifiee" }

    /// Réunion tenue dont le relevé n'est pas encore diffusé aux convoqués.
    public static func diffusable(_ r: ReunionVue) -> Bool { r.statut == "tenue" && r.diffuseLe == nil }

    public static func nomConvoque(_ c: ConvoqueVue) -> String { c.libelle ?? libelleQualite(c.qualite) }

    public static func libellePresence(_ c: ConvoqueVue) -> String {
        switch c.present {
        case .some(true): return "Présent"
        case .some(false): return "Absent"
        case .none: return "Présence non saisie"
        }
    }

    public static func libelleReports(_ n: Int) -> String? {
        n <= 0 ? nil : (n == 1 ? "Reportée 1 fois" : "Reportée \(n) fois")
    }

    /// Chaîne rognée ; `nil` si vide.
    public static func propre(_ s: String?) -> String? {
        guard let t = s?.trimmingCharacters(in: .whitespacesAndNewlines), !t.isEmpty else { return nil }
        return t
    }

    private static func longueur(_ s: String) -> Int { Inclusion.net(s).unicodeScalars.count }

    /// `nil` : recevable. Le serveur borne aussi la date (d'aujourd'hui à un an).
    public static func erreurPlanification(eleveId: String?, nature: String, jour: String, lieu: String?) -> String? {
        if eleveId == nil { return "Choisissez l'élève." }
        if !natures.contains(nature) { return "Choisissez la nature de la réunion." }
        if jour.isEmpty { return "Choisissez le jour." }
        if let l = lieu, longueur(l) > lieuMax { return "Un lieu de \(lieuMax) caractères au plus." }
        return nil
    }

    public static func corpsPlanification(eleveId: String, nature: String, jour: String, heure: String?, lieu: String?) -> PlanifierBody {
        PlanifierBody(eleveId: eleveId, nature: nature, jour: jour, heure: heure, lieu: propre(lieu))
    }

    public static func intentionPlanification(_ c: PlanifierBody) -> String {
        "reunion-planifier:\(c.eleveId)\u{1F}\(c.nature)\u{1F}\(c.jour)\u{1F}\(c.heure ?? "")\u{1F}\(c.lieu ?? "")"
    }

    public static func intentionReport(_ id: String, _ c: ReporterBody) -> String { "reunion-report:\(id)\u{1F}\(c.jour)\u{1F}\(c.heure ?? "")" }

    public static func intentionAnnulation(_ id: String, _ c: AnnulerBody) -> String { "reunion-annuler:\(id)\u{1F}\(c.motif)" }

    public static func intentionConvocation(_ id: String, _ c: ConvoquerBody) -> String {
        "reunion-convoquer:\(id)\u{1F}\(c.qualite)\u{1F}\(c.agentId ?? "")\u{1F}\(c.nomExterne ?? "")"
    }

    public static func intentionDeconvocation(_ id: String, participant: String) -> String { "reunion-deconvoquer:\(id)\u{1F}\(participant)" }

    public static func intentionDiffusion(_ id: String) -> String { "reunion-diffuser:\(id)" }

    /// Convocation d'un agent avec compte (choisi dans l'annuaire) ou d'un intervenant extérieur (nom libre), jamais les deux.
    public static func erreurConvocation(qualite: String, agentId: String?, nomExterne: String?) -> String? {
        if !qualitesPersonnel.contains(qualite) { return "Choisissez la qualité du convoqué." }
        let nom = propre(nomExterne)
        if agentId == nil && nom == nil { return "Choisissez un agent ou saisissez le nom de l'intervenant." }
        if agentId != nil && nom != nil { return "Un agent ou un intervenant extérieur, pas les deux." }
        if let n = nom, n.unicodeScalars.count > nomExterneMax { return "Un nom de \(nomExterneMax) caractères au plus." }
        return nil
    }

    public static func corpsConvocation(qualite: String, agentId: String?, nomExterne: String?) -> ConvoquerBody {
        ConvoquerBody(qualite: qualite, agentId: agentId, nomExterne: agentId == nil ? propre(nomExterne) : nil)
    }

    /// Présences saisies pour tous les convoqués (une valeur par convoqué), décisions sans mesure ; sans doublon.
    public static func corpsTenue(presences: [String: Bool], decisions: [String]) -> TenirBody {
        var vues = Set<String>()
        let d = decisions.filter { decisionsSansMesure.contains($0) && vues.insert($0).inserted }.map { DecisionReunionBody(decision: $0) }
        let p = presences.keys.sorted().map { PresenceBody(participantId: $0, present: presences[$0] ?? false) }
        return TenirBody(presences: p, decisions: d)
    }

    public static func erreurTenue(_ r: ReunionVue, presences: [String: Bool]) -> String? {
        if r.convoques.contains(where: { presences[$0.id] == nil }) { return "Indiquez la présence de chaque convoqué." }
        return nil
    }

    public static func intentionTenue(_ id: String, _ c: TenirBody) -> String {
        "reunion-tenue:\(id)\u{1F}" + c.presences.map { "\($0.participantId)=\($0.present)" }.joined(separator: ",")
            + "\u{1F}" + c.decisions.map(\.decision).joined(separator: ",")
    }

    public static func corpsCompteRendu(_ texte: String) -> CompteRenduBody { CompteRenduBody(texte: Inclusion.net(texte)) }

    /// 1 à 4000 caractères. Le refus éventuel d'un diagnostic ne se vérifie que côté serveur (avertissement doux).
    public static func erreurCompteRendu(_ texte: String) -> String? {
        let n = longueur(texte)
        if n == 0 { return "Écrivez le compte rendu." }
        if n > compteRenduMax { return "Un compte rendu de \(compteRenduMax) caractères au plus." }
        return nil
    }

    public static func intentionCompteRendu(_ id: String, _ c: CompteRenduBody) -> String { "reunion-cr:\(id)\u{1F}\(c.texte)" }

    public static func corpsBilan(matiere: String, texte: String) -> NouveauBilanBody {
        NouveauBilanBody(matiere: Inclusion.net(matiere), texte: Inclusion.net(texte))
    }

    /// `nil` : recevable (matière de 1 à 80 caractères, texte de 1 à 4000).
    public static func erreurBilan(matiere: String, texte: String) -> String? {
        let m = longueur(matiere)
        if m == 0 || m > matiereMax { return "Indiquez la matière (\(matiereMax) caractères au plus)." }
        let n = longueur(texte)
        if n == 0 { return "Écrivez le bilan." }
        if n > bilanMax { return "Un bilan de \(bilanMax) caractères au plus." }
        return nil
    }

    public static func intentionBilan(_ id: String, _ c: NouveauBilanBody) -> String { "reunion-bilan:\(id)\u{1F}\(c.matiere)\u{1F}\(c.texte)" }

    public static func intentionDemandeBilans(_ id: String, _ c: DemanderBilansBody) -> String { "reunion-bilans-demande:\(id)\u{1F}\(c.limite ?? "")" }

    /// « Bilan à rendre pour le 12/01/2027, avant le 05/01/2027 ; déjà rédigé : Maths, Français ».
    public static func detailBilan(_ b: BilanARediger, dateFr: (String) -> String) -> String {
        var p = ["Réunion le \(dateFr(b.jour))"]
        if let l = b.limite { p.append("à rendre avant le \(dateFr(l))") }
        if !b.dejaRediges.isEmpty { p.append("déjà rédigé : " + b.dejaRediges.joined(separator: ", ")) }
        return p.joined(separator: " · ")
    }
}
