import Foundation

// MARK: Premier degré (socle 50, lot E50-8) : l'appel de l'école, le cahier journal, le livret et l'équipe de classe
// Miroir de `Ecole.kt`. Sources : `ent-types/src/ecole.rs` (appel), `ent-db/src/ecole_e1.rs`, `ecole_e2.rs`, `ecole_e3.rs`,
// `ecole_e5.rs` ; routes `/ecoles/*` et, pour les classes et les noms des élèves, `/referentiel/mes-classes` et
// `/referentiel/classes/{id}`. Conception : `docs/socles/50_PREMIER_DEGRE.md`. Le serveur décide de tout : droits, portée
// « ma classe », élèves attendus, jours de classe, clôture, visa. L'appli ne code aucune règle métier.
// Sur le web (D-003) : profil d'école, export ONDE, liste communale, affectation de l'équipe, réouverture après visa.

/// Une classe du professeur (`GET /referentiel/mes-classes`).
public struct ClasseEcole: Codable, Identifiable, Equatable, Sendable {
    public let id: String
    public let anneeId: String
    public let code: String
    public let libelle: String?
    public let niveau: String?
    public let effectif: Int?

    public init(id: String, anneeId: String, code: String, libelle: String? = nil, niveau: String? = nil, effectif: Int? = nil) {
        self.id = id; self.anneeId = anneeId; self.code = code; self.libelle = libelle; self.niveau = niveau; self.effectif = effectif
    }
}

/// Un élève de la classe (nom pour l'appel et le livret).
public struct EleveClasseEcole: Codable, Identifiable, Equatable, Sendable {
    public let id: String
    public let nom: String
    public let prenom: String
    public let status: String?

    public init(id: String, nom: String, prenom: String, status: String? = nil) {
        self.id = id; self.nom = nom; self.prenom = prenom; self.status = status
    }
}

/// `GET /referentiel/classes/{id}` : seul le contenu utile au premier degré est lu.
public struct ClasseDetailEcole: Codable, Equatable, Sendable {
    public let classe: ClasseEcole
    public let jour: String?
    public let eleves: [EleveClasseEcole]?

    public init(classe: ClasseEcole, jour: String? = nil, eleves: [EleveClasseEcole]? = nil) {
        self.classe = classe; self.jour = jour; self.eleves = eleves
    }
}

/// Ligne d'un appel de demi-journée.
public struct LigneAppelEcole: Codable, Equatable, Sendable {
    public let eleveId: String
    /// `present`, `absent` ou `retard`.
    public let statut: String
    public let heureArrivee: String?
    public let motif: String?

    public init(eleveId: String, statut: String, heureArrivee: String? = nil, motif: String? = "inconnu") {
        self.eleveId = eleveId; self.statut = statut; self.heureArrivee = heureArrivee; self.motif = motif
    }
}

/// Appel d'une classe pour une demi-journée : lignes saisies et élèves attendus.
public struct AppelEcole: Codable, Identifiable, Equatable, Sendable {
    public let id: String
    public let classeId: String
    public let jour: String
    public let demiJournee: String
    public let cloture: Bool?
    public let lignes: [LigneAppelEcole]?
    public let attendus: [String]?

    public init(id: String, classeId: String, jour: String, demiJournee: String, cloture: Bool? = false,
                lignes: [LigneAppelEcole]? = [], attendus: [String]? = []) {
        self.id = id; self.classeId = classeId; self.jour = jour; self.demiJournee = demiJournee
        self.cloture = cloture; self.lignes = lignes; self.attendus = attendus
    }

    public var estCloture: Bool { cloture ?? false }
    public var attendusListe: [String] { attendus ?? [] }
}

/// Ligne envoyée à `POST /ecoles/appels/{id}/lignes`.
public struct LigneAppelEcoleSaisie: Codable, Equatable, Sendable {
    public let eleveId: String
    public let statut: String
    public let heureArrivee: String?
    public let motif: String?

    public init(eleveId: String, statut: String, heureArrivee: String? = nil, motif: String? = nil) {
        self.eleveId = eleveId; self.statut = statut; self.heureArrivee = heureArrivee; self.motif = motif
    }
}

struct OuvrirAppelEcoleBody: Encodable, Sendable {
    let classeId: String
    let jour: String
    let demiJournee: String
}

struct SaisirAppelEcoleBody: Encodable, Sendable { let lignes: [LigneAppelEcoleSaisie] }
struct RouvrirAppelEcoleBody: Encodable, Sendable { let motif: String }

/// Entrée d'une page du cahier journal.
public struct EntreeCahierJournal: Codable, Equatable, Sendable {
    public let rang: Int?
    public let demiJournee: String
    public let domaine: String
    public let contenu: String

    public init(rang: Int? = 0, demiJournee: String, domaine: String, contenu: String) {
        self.rang = rang; self.demiJournee = demiJournee; self.domaine = domaine; self.contenu = contenu
    }
}

/// Page du cahier journal d'une classe pour un jour (`GET` rend `null` tant qu'aucune page n'existe).
public struct PageCahierJournal: Codable, Identifiable, Equatable, Sendable {
    public let id: String
    public let classeId: String
    public let jour: String
    public let visee: Bool?
    public let entrees: [EntreeCahierJournal]?

    public init(id: String, classeId: String, jour: String, visee: Bool? = false, entrees: [EntreeCahierJournal]? = []) {
        self.id = id; self.classeId = classeId; self.jour = jour; self.visee = visee; self.entrees = entrees
    }

    public var estVisee: Bool { visee ?? false }
    public var entreesListe: [EntreeCahierJournal] { entrees ?? [] }
}

public struct EntreeCahierSaisie: Codable, Equatable, Sendable {
    public let demiJournee: String
    public let domaine: String
    public let contenu: String

    public init(demiJournee: String, domaine: String, contenu: String) {
        self.demiJournee = demiJournee; self.domaine = domaine; self.contenu = contenu
    }
}

struct EcrireCahierJournalBody: Encodable, Sendable { let entrees: [EntreeCahierSaisie] }

/// Position d'un élève sur un domaine du livret.
public struct PositionLivret: Codable, Equatable, Sendable {
    public let domaine: String
    public let maitrise: String

    public init(domaine: String, maitrise: String) { self.domaine = domaine; self.maitrise = maitrise }
}

/// Livret d'un élève pour une période (`GET /ecoles/livret/{annee}/{eleve}/{periode}`).
public struct LivretPeriode: Codable, Equatable, Sendable {
    public let eleveId: String
    public let anneeId: String
    public let periode: String
    public let domainesAttendus: [String]?
    public let positions: [PositionLivret]?
    public let appreciation: String?
    public let vise: Bool?

    public init(eleveId: String, anneeId: String, periode: String, domainesAttendus: [String]? = [], positions: [PositionLivret]? = [],
                appreciation: String? = nil, vise: Bool? = false) {
        self.eleveId = eleveId; self.anneeId = anneeId; self.periode = periode; self.domainesAttendus = domainesAttendus
        self.positions = positions; self.appreciation = appreciation; self.vise = vise
    }

    public var domaines: [String] { domainesAttendus ?? [] }
    public var estVise: Bool { vise ?? false }
}

struct PositionsLivretBody: Encodable, Sendable { let positions: [PositionLivret] }
struct AppreciationLivretBody: Encodable, Sendable { let appreciation: String }

/// Membre de l'équipe d'une classe (le serveur ne rend que l'identifiant de la personne).
public struct MembreEquipeClasse: Codable, Identifiable, Equatable, Sendable {
    public let id: String
    public let userId: String
    /// `titulaire`, `remplacant`, `decloisonne`, `decharge` ou `atsem`.
    public let fonction: String
    public let du: String
    public let au: String?

    public init(id: String, userId: String, fonction: String, du: String, au: String? = nil) {
        self.id = id; self.userId = userId; self.fonction = fonction; self.du = du; self.au = au
    }
}

/// Une classe au tableau de l'école (`GET /ecoles/tableau`).
public struct ClasseTableau: Codable, Equatable, Identifiable, Sendable {
    public let classeId: String
    public let libelle: String
    public let effectif: Int
    public let matin: String
    public let apresMidi: String
    public var id: String { classeId }

    public init(classeId: String, libelle: String, effectif: Int, matin: String, apresMidi: String) {
        self.classeId = classeId; self.libelle = libelle; self.effectif = effectif; self.matin = matin; self.apresMidi = apresMidi
    }
}

/// Élève dont les absences sans motif légitime atteignent le seuil.
public struct AlerteEleveEcole: Codable, Equatable, Identifiable, Sendable {
    public let eleveId: String
    public let nom: String
    public let prenom: String
    public let classe: String
    public let demiJournees: Int
    public var id: String { eleveId }
}

public struct EcoleTableau: Codable, Equatable, Identifiable, Sendable {
    public let siteId: String
    public let nom: String
    public let seuil: Int
    public let sansClasse: String?
    public let classes: [ClasseTableau]
    public let alertes: [AlerteEleveEcole]
    public var id: String { siteId }
}

public struct TableauEcoles: Codable, Equatable, Sendable {
    public let jour: String
    public let ecoles: [EcoleTableau]
}

/// Saisie en cours d'une ligne d'appel (avant envoi). `statut` nil : l'élève n'est pas encore pointé.
public struct SaisieAppel: Equatable, Sendable {
    public var statut: String?
    public var heure: String
    public var motif: String

    public init(statut: String? = nil, heure: String = "", motif: String = "inconnu") {
        self.statut = statut; self.heure = heure; self.motif = motif
    }
}

/// Saisie en cours d'une entrée du cahier journal.
public struct EntreeEdition: Equatable, Identifiable, Sendable {
    /// Identité locale de l'entrée (liste modifiable à l'écran) : n'est jamais envoyée au serveur.
    public let id = UUID()
    public var demiJournee: String
    public var domaine: String
    public var contenu: String

    public init(demiJournee: String = "matin", domaine: String = "francais", contenu: String = "") {
        self.demiJournee = demiJournee; self.domaine = domaine; self.contenu = contenu
    }
}

public extension Module {
    static let ecole = Module(id: "ecole", titre: "École", ordre: 212, symbole: "building.columns")
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur valide, droits compris.
public enum Ecole {
    /// Proposé au personnel qui enseigne ou qui peut faire l'appel de tout l'établissement ; le serveur juge chaque appel.
    public static let declaration = DeclarationModule(.ecole) { c in
        c.profil == .personnel && (c.enseigne || c.a("appel.faire_tout") || c.a("cahier.viser"))
    }

    public static let messageCoupure = "La connexion a échoué. Réessayez sans quitter l'écran : rien ne sera enregistré deux fois, et quitter l'écran effacerait la saisie non envoyée."

    // MARK: Classes

    private static let niveaux: Set<String> = ["TPS", "PS", "MS", "GS", "CP", "CE1", "CE2", "CM1", "CM2"]

    /// Le niveau (« CE1 », « CE1-CE2 », « CM2 ») est un niveau du premier degré ; `nil` si inconnu (le serveur tranchera).
    public static func niveauPremierDegre(_ niveau: String?) -> Bool? {
        guard let n = niveau, !n.trimmingCharacters(in: .whitespaces).isEmpty else { return nil }
        let jetons = n.uppercased().split(whereSeparator: { !($0.isLetter || $0.isNumber) }).map(String.init)
        return jetons.contains { niveaux.contains($0) }
    }

    /// Classes du premier degré ; si aucune n'est reconnue, toutes (le serveur refuse ce qui n'est pas une école).
    public static func classesAffichees(_ classes: [ClasseEcole]) -> [ClasseEcole] {
        let ecoles = classes.filter { niveauPremierDegre($0.niveau) != false }
        return ecoles.isEmpty ? classes : ecoles
    }

    public static func titreClasse(_ c: ClasseEcole) -> String {
        if let l = c.libelle, !l.trimmingCharacters(in: .whitespaces).isEmpty { return l }
        return c.code
    }

    public static func nomEleve(_ eleves: [EleveClasseEcole], _ id: String) -> String {
        guard let e = eleves.first(where: { $0.id == id }) else { return "Élève" }
        return "\(e.prenom) \(e.nom)".trimmingCharacters(in: .whitespaces)
    }

    /// Les élèves dans l'ordre alphabétique du nom puis du prénom. Avec `attendus`, la liste est celle de l'appel : un
    /// attendu dont le nom manque garde sa ligne (« Élève »), pour ne jamais être pointé sans être vu.
    public static func elevesTries(_ eleves: [EleveClasseEcole], attendus: [String]? = nil) -> [EleveClasseEcole] {
        let liste = attendus.map { ids in
            ids.map { id in eleves.first { $0.id == id } ?? EleveClasseEcole(id: id, nom: "", prenom: "Élève") }
        } ?? eleves
        return liste
            .sorted { a, b in
                let (na, nb) = (a.nom.lowercased(), b.nom.lowercased())
                return na != nb ? na < nb : a.prenom.lowercased() < b.prenom.lowercased()
            }
    }

    // MARK: Appel

    public static let demiJournees = ["matin", "apres_midi"]
    public static let motifs = ["inconnu", "maladie", "rdv_medical", "famille", "transport", "intemperies", "autre"]

    /// Motifs de réouverture d'un appel clôturé : la liste codée du serveur, distincte des motifs d'absence.
    public static let motifsReouverture = ["erreur_saisie", "information_tardive", "demande_famille", "autre"]

    public static func libelleMotifReouverture(_ code: String) -> String {
        switch code {
        case "erreur_saisie": return "Erreur de saisie"
        case "information_tardive": return "Information arrivée après coup"
        case "demande_famille": return "Demande de la famille"
        default: return "Autre"
        }
    }

    /// La correction d'un appel clôturé appartient à la direction et au secrétariat, pas au professeur (le serveur juge).
    public static func peutRouvrirAppel(role: String) -> Bool { role != "prof" }

    public static func libelleDemiJournee(_ code: String) -> String {
        switch code {
        case "matin": return "Matin"
        case "apres_midi": return "Après-midi"
        default: return code
        }
    }

    /// Matin avant 12 h, après-midi ensuite (comme le web).
    public static func demiJourneeParDefaut(heure: Int) -> String { heure < 12 ? "matin" : "apres_midi" }

    public static func libelleMotif(_ code: String) -> String {
        switch code {
        case "inconnu": return "Motif non connu"
        case "maladie": return "Maladie"
        case "rdv_medical": return "Rendez-vous médical"
        case "famille": return "Raison familiale"
        case "transport": return "Transport"
        case "intemperies": return "Intempéries"
        case "autre": return "Autre"
        default: return code
        }
    }

    public static func libelleStatut(_ code: String?) -> String {
        switch code {
        case "present": return "Présent"
        case "absent": return "Absent"
        case "retard": return "En retard"
        default: return "À pointer"
        }
    }

    /// Reprend les lignes déjà enregistrées de l'appel (reprise d'un appel commencé ou correction).
    public static func saisiesDepuis(_ appel: AppelEcole) -> [String: SaisieAppel] {
        var out: [String: SaisieAppel] = [:]
        for l in appel.lignes ?? [] {
            let motif = (l.motif?.isEmpty == false) ? l.motif! : "inconnu"
            out[l.eleveId] = SaisieAppel(statut: l.statut, heure: String((l.heureArrivee ?? "").prefix(5)), motif: motif)
        }
        return out
    }

    /// « Tous présents » : pointe présents les élèves attendus qui ne sont pas encore pointés (jamais les absents déjà notés).
    public static func toutPresent(_ attendus: [String], _ saisies: [String: SaisieAppel]) -> [String: SaisieAppel] {
        var out = saisies
        for id in attendus where out[id]?.statut == nil { out[id] = SaisieAppel(statut: "present") }
        return out
    }

    public static func sansStatut(_ attendus: [String], _ saisies: [String: SaisieAppel]) -> [String] {
        attendus.filter { saisies[$0]?.statut == nil }
    }

    public static func erreurHeure(_ s: SaisieAppel) -> String? {
        s.statut == "retard" && Retards.heure(s.heure) == nil ? "Heure d'arrivée au format 08:20." : nil
    }

    /// Première erreur de saisie à corriger avant l'envoi (`nil` : prêt).
    public static func erreurSaisie(_ saisies: [String: SaisieAppel], _ eleves: [EleveClasseEcole]) -> String? {
        for id in saisies.keys.sorted() {
            if let s = saisies[id], let e = erreurHeure(s) { return "\(nomEleve(eleves, id)) : \(e)" }
        }
        return nil
    }

    /// Lignes à envoyer : seulement les élèves pointés ; un présent n'a ni heure ni motif, un retard n'a pas de motif.
    public static func lignesAEnvoyer(_ saisies: [String: SaisieAppel]) -> [LigneAppelEcoleSaisie] {
        var out: [LigneAppelEcoleSaisie] = []
        for (id, s) in saisies {
            switch s.statut {
            case "present": out.append(LigneAppelEcoleSaisie(eleveId: id, statut: "present"))
            case "absent": out.append(LigneAppelEcoleSaisie(eleveId: id, statut: "absent", motif: s.motif.isEmpty ? "inconnu" : s.motif))
            case "retard": out.append(LigneAppelEcoleSaisie(eleveId: id, statut: "retard", heureArrivee: Retards.heure(s.heure)))
            default: break
            }
        }
        return out.sorted { $0.eleveId < $1.eleveId }
    }

    /// « 12 présents · 2 absents · 1 en retard · 3 à pointer ».
    public static func resume(_ attendus: [String], _ saisies: [String: SaisieAppel]) -> String {
        func n(_ statut: String?) -> Int { attendus.filter { saisies[$0]?.statut == statut }.count }
        let (p, a, r, reste) = (n("present"), n("absent"), n("retard"), n(nil))
        return ["\(p) \(p > 1 ? "présents" : "présent")", "\(a) \(a > 1 ? "absents" : "absent")", "\(r) en retard", "\(reste) à pointer"]
            .joined(separator: " · ")
    }

    public static func confirmationCloture(_ attendus: [String], _ saisies: [String: SaisieAppel], demi: String) -> String {
        "Clôturer l'appel du \(libelleDemiJournee(demi).lowercased()) ? \(resume(attendus, saisies)). Une correction ensuite demandera un motif."
    }

    public static func motifReouvertureValide(_ motif: String) -> Bool {
        motifsReouverture.contains(motif)
    }

    // MARK: Cahier journal

    public static let domainesCahier = [
        "langage", "francais", "mathematiques", "langues_vivantes", "eps", "arts", "emc",
        "sciences", "histoire_geographie", "explorer_le_monde", "numerique", "vie_de_classe", "autre",
    ]
    public static let cahierEntreesMax = 40
    public static let cahierContenuMax = 2000

    public static func libelleDomaine(_ code: String) -> String {
        switch code {
        case "langage": return "Langage"
        case "francais": return "Français"
        case "mathematiques": return "Mathématiques"
        case "langues_vivantes": return "Langues vivantes"
        case "eps": return "EPS"
        case "arts": return "Arts"
        case "emc": return "Enseignement moral et civique"
        case "sciences": return "Sciences"
        case "histoire_geographie": return "Histoire-géographie"
        case "explorer_le_monde": return "Explorer le monde"
        case "numerique": return "Numérique"
        case "vie_de_classe": return "Vie de classe"
        case "autre": return "Autre"
        default: return code
        }
    }

    public static func editionDepuis(_ page: PageCahierJournal?) -> [EntreeEdition] {
        (page?.entreesListe ?? []).sorted { ($0.rang ?? 0) < ($1.rang ?? 0) }
            .map { EntreeEdition(demiJournee: $0.demiJournee, domaine: $0.domaine, contenu: $0.contenu) }
    }

    public static func erreurCahier(_ entrees: [EntreeEdition]) -> String? {
        if entrees.count > cahierEntreesMax { return "Au plus \(cahierEntreesMax) entrées par page." }
        for (i, e) in entrees.enumerated() {
            let t = e.contenu.trimmingCharacters(in: .whitespacesAndNewlines)
            if t.isEmpty { return "L'entrée \(i + 1) est vide : rédigez-la ou supprimez-la." }
            if t.count > cahierContenuMax { return "L'entrée \(i + 1) dépasse \(cahierContenuMax) caractères." }
        }
        return nil
    }

    /// Matin d'abord, puis après-midi ; l'ordre de saisie est gardé dans chaque demi-journée.
    public static func entreesAEnvoyer(_ entrees: [EntreeEdition]) -> [EntreeCahierSaisie] {
        entrees.enumerated()
            .sorted { a, b in
                let (da, db) = (demiJournees.firstIndex(of: a.element.demiJournee) ?? 9, demiJournees.firstIndex(of: b.element.demiJournee) ?? 9)
                return da != db ? da < db : a.offset < b.offset
            }
            .map { EntreeCahierSaisie(demiJournee: $0.element.demiJournee, domaine: $0.element.domaine,
                                      contenu: $0.element.contenu.trimmingCharacters(in: .whitespacesAndNewlines)) }
    }

    public static func resumeCahier(_ page: PageCahierJournal?) -> String {
        guard let p = page else { return "Aucune page pour ce jour." }
        if p.estVisee { return "Page visée par la direction : elle ne peut plus être modifiée." }
        let n = p.entreesListe.count
        if n == 0 { return "Page vide." }
        return "\(n) \(n > 1 ? "entrées" : "entrée") · à viser par la direction."
    }

    // MARK: Tableau de l'école

    public static func libelleEtatAppel(_ etat: String) -> String {
        switch etat {
        case "fait": return "fait"
        case "en_cours": return "en cours"
        case "a_faire": return "à faire"
        case "en_retard": return "en retard"
        case "sans_classe": return "pas de classe"
        default: return etat
        }
    }

    public static func resumeRetards(_ classes: [ClasseTableau]) -> String {
        let n = classes.reduce(0) { $0 + ($1.matin == "en_retard" ? 1 : 0) + ($1.apresMidi == "en_retard" ? 1 : 0) }
        switch n {
        case 0: return "Aucun appel en retard."
        case 1: return "1 appel en retard."
        default: return "\(n) appels en retard."
        }
    }

    // MARK: Livret

    public static let periodes = ["T1", "T2", "T3", "S1", "S2", "BF"]
    public static let maitrises = ["non_atteints", "partiellement_atteints", "atteints", "depasses"]
    public static let appreciationMax = 600

    public static func libellePeriode(_ code: String) -> String {
        switch code {
        case "T1": return "Trimestre 1"
        case "T2": return "Trimestre 2"
        case "T3": return "Trimestre 3"
        case "S1": return "Semestre 1"
        case "S2": return "Semestre 2"
        case "BF": return "Bilan de fin de cycle"
        default: return code
        }
    }

    public static func libelleMaitrise(_ code: String?) -> String {
        switch code {
        case "non_atteints": return "Objectifs non atteints"
        case "partiellement_atteints": return "Objectifs partiellement atteints"
        case "atteints": return "Objectifs atteints"
        case "depasses": return "Objectifs dépassés"
        default: return "Pas encore positionné"
        }
    }

    public static func libelleDomaineLivret(_ code: String) -> String { libelleDomaine(code) }

    public static func choixDepuis(_ livret: LivretPeriode) -> [String: String] {
        var out: [String: String] = [:]
        for p in livret.positions ?? [] { out[p.domaine] = p.maitrise }
        return out
    }

    /// Positions à envoyer : les domaines attendus déjà choisis, dans l'ordre du serveur.
    public static func positionsAEnvoyer(_ attendus: [String], _ choix: [String: String]) -> [PositionLivret] {
        attendus.compactMap { d in choix[d].map { PositionLivret(domaine: d, maitrise: $0) } }
    }

    public static func erreurAppreciation(_ texte: String) -> String? {
        texte.trimmingCharacters(in: .whitespacesAndNewlines).count > appreciationMax ? "L'appréciation dépasse \(appreciationMax) caractères." : nil
    }

    /// Domaines du cycle 1 et des cycles 2-3, comme le serveur.
    private static let domainesParCycle: [[String]] = [
        ["langage", "eps", "arts", "mathematiques", "explorer_le_monde"],
        ["francais", "mathematiques", "langues_vivantes", "eps", "arts", "emc", "sciences", "histoire_geographie", "numerique"],
    ]

    /// Le visa exige une appréciation et tous les domaines d'un des cycles de la classe : une classe à deux cycles
    /// (GS-CP) n'exige pas les deux. Le serveur reste juge.
    public static func pretAViser(_ livret: LivretPeriode, _ choix: [String: String], _ appreciation: String) -> Bool {
        let attendus = livret.domaines
        if livret.estVise || attendus.isEmpty || appreciation.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { return false }
        return attendus.allSatisfy { choix[$0] != nil }
            || domainesParCycle.contains { c in c.allSatisfy { attendus.contains($0) && choix[$0] != nil } }
    }

    /// Seules les positions qui diffèrent de ce qui a été lu : ne pas reprendre à son compte la saisie d'un autre.
    public static func choixModifies(_ livret: LivretPeriode, _ choix: [String: String]) -> [String: String] {
        let lus = choixDepuis(livret)
        return choix.filter { lus[$0.key] != $0.value }
    }

    public static func appreciationModifiee(_ livret: LivretPeriode, _ appreciation: String) -> Bool {
        appreciation.trimmingCharacters(in: .whitespacesAndNewlines) != (livret.appreciation ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
    }

    public static func aDesChangements(_ livret: LivretPeriode, _ choix: [String: String], _ appreciation: String) -> Bool {
        !choixModifies(livret, choix).isEmpty || appreciationModifiee(livret, appreciation)
    }

    /// Le visa ne porte que sur ce qui est enregistré : rien ne doit rester à envoyer.
    public static func visaPossible(_ livret: LivretPeriode, _ choix: [String: String], _ appreciation: String) -> Bool {
        !aDesChangements(livret, choix, appreciation) && pretAViser(livret, choix, appreciation)
    }

    public static func resumeLivret(_ livret: LivretPeriode, _ choix: [String: String]) -> String {
        let faits = livret.domaines.filter { choix[$0] != nil }.count
        let total = livret.domaines.count
        if livret.estVise { return "Livret visé par la direction." }
        if total == 0 { return "Aucun domaine à positionner pour cette classe." }
        return "\(faits) domaine\(faits > 1 ? "s" : "") sur \(total) positionné\(faits > 1 ? "s" : "")."
    }

    // MARK: Équipe

    private static let ordreFonctions = ["titulaire", "remplacant", "decloisonne", "decharge", "atsem"]

    public static func libelleFonction(_ code: String) -> String {
        switch code {
        case "titulaire": return "Enseignant titulaire"
        case "remplacant": return "Enseignant remplaçant"
        case "decloisonne": return "Enseignant en décloisonnement"
        case "decharge": return "Enseignant en décharge"
        case "atsem": return "ATSEM"
        default: return code
        }
    }

    public static func equipeTriee(_ equipe: [MembreEquipeClasse]) -> [MembreEquipeClasse] {
        func rang(_ m: MembreEquipeClasse) -> Int { ordreFonctions.firstIndex(of: m.fonction) ?? ordreFonctions.count }
        return equipe.sorted { a, b in rang(a) != rang(b) ? rang(a) < rang(b) : a.du < b.du }
    }

    /// « depuis le 01/09/2026 » ou « du 01/09/2026 au 30/06/2027 » (dates `AAAA-MM-JJ`, formatées par `dateFr`).
    public static func periodeEquipe(_ m: MembreEquipeClasse, dateFr: (String) -> String) -> String {
        guard let au = m.au else { return "depuis le \(dateFr(m.du))" }
        return "du \(dateFr(m.du)) au \(dateFr(au))"
    }

    /// Le membre est en poste ce `jour` (les dates ISO se comparent comme du texte).
    public static func enPoste(_ m: MembreEquipeClasse, jour: String) -> Bool {
        m.du <= jour && (m.au == nil || jour <= m.au!)
    }

    public static func libelleMembre(_ m: MembreEquipeClasse, moi: String?) -> String {
        m.userId == moi ? "\(libelleFonction(m.fonction)) (vous)" : libelleFonction(m.fonction)
    }
}

// MARK: Appels

public extension ApiClient {
    func mesClassesEcole(_ jour: String) async throws -> [ClasseEcole] { try await get("/referentiel/mes-classes?jour=\(q(jour))&premier_degre=true") }

    func classeEcole(_ id: String, jour: String) async throws -> ClasseDetailEcole { try await get("/referentiel/classes/\(seg(id))?jour=\(q(jour))") }

    /// Ouvre (ou retrouve) l'appel de la classe ce jour-là : idempotent côté serveur.
    func ouvrirAppelEcole(classeId: String, jour: String, demiJournee: String, cle: String? = nil) async throws -> AppelEcole {
        try decoder(try await envoyer("POST", "/ecoles/appels", corps: try Self.encodeur.encode(OuvrirAppelEcoleBody(classeId: classeId, jour: jour, demiJournee: demiJournee)), cle: cle))
    }

    func saisirAppelEcole(_ appelId: String, lignes: [LigneAppelEcoleSaisie], cle: String? = nil) async throws -> AppelEcole {
        try decoder(try await envoyer("POST", "/ecoles/appels/\(seg(appelId))/lignes", corps: try Self.encodeur.encode(SaisirAppelEcoleBody(lignes: lignes)), cle: cle))
    }

    func cloturerAppelEcole(_ appelId: String, cle: String? = nil) async throws -> AppelEcole {
        try decoder(try await envoyer("POST", "/ecoles/appels/\(seg(appelId))/cloturer", corps: Data("{}".utf8), cle: cle))
    }

    func rouvrirAppelEcole(_ appelId: String, motif: String, cle: String? = nil) async throws -> AppelEcole {
        try decoder(try await envoyer("POST", "/ecoles/appels/\(seg(appelId))/rouvrir", corps: try Self.encodeur.encode(RouvrirAppelEcoleBody(motif: motif)), cle: cle))
    }

    func cahierJournal(classeId: String, jour: String) async throws -> PageCahierJournal? {
        try await get("/ecoles/classes/\(seg(classeId))/cahier-journal/\(seg(jour))")
    }

    func ecrireCahierJournal(classeId: String, jour: String, entrees: [EntreeCahierSaisie], cle: String? = nil) async throws -> PageCahierJournal {
        try decoder(try await envoyer("PUT", "/ecoles/classes/\(seg(classeId))/cahier-journal/\(seg(jour))", corps: try Self.encodeur.encode(EcrireCahierJournalBody(entrees: entrees)), cle: cle))
    }

    func viserCahierJournal(_ pageId: String, cle: String? = nil) async throws -> PageCahierJournal {
        try decoder(try await envoyer("POST", "/ecoles/cahier-journal/\(seg(pageId))/viser", corps: Data("{}".utf8), cle: cle))
    }

    func rouvrirCahierJournal(_ pageId: String, cle: String? = nil) async throws -> PageCahierJournal {
        try decoder(try await envoyer("POST", "/ecoles/cahier-journal/\(seg(pageId))/rouvrir", corps: Data("{}".utf8), cle: cle))
    }

    private func cheminLivret(_ annee: String, _ eleve: String, _ periode: String) -> String {
        "/ecoles/livret/\(seg(annee))/\(seg(eleve))/\(seg(periode))"
    }

    func livretEcole(annee: String, eleve: String, periode: String) async throws -> LivretPeriode {
        try await get(cheminLivret(annee, eleve, periode))
    }

    func positionnerLivretEcole(annee: String, eleve: String, periode: String, positions: [PositionLivret], cle: String? = nil) async throws -> LivretPeriode {
        try decoder(try await envoyer("PUT", cheminLivret(annee, eleve, periode) + "/positions", corps: try Self.encodeur.encode(PositionsLivretBody(positions: positions)), cle: cle))
    }

    func apprecierLivretEcole(annee: String, eleve: String, periode: String, appreciation: String, cle: String? = nil) async throws -> LivretPeriode {
        try decoder(try await envoyer("PUT", cheminLivret(annee, eleve, periode) + "/appreciation", corps: try Self.encodeur.encode(AppreciationLivretBody(appreciation: appreciation)), cle: cle))
    }

    func viserLivretEcole(annee: String, eleve: String, periode: String, cle: String? = nil) async throws -> LivretPeriode {
        try decoder(try await envoyer("POST", cheminLivret(annee, eleve, periode) + "/viser", corps: Data("{}".utf8), cle: cle))
    }

    func tableauEcoles(_ jour: String) async throws -> TableauEcoles { try await get("/ecoles/tableau?jour=\(q(jour))") }

    func equipeClasseEcole(_ classeId: String) async throws -> [MembreEquipeClasse] { try await get("/ecoles/classes/\(seg(classeId))/equipe") }
}
