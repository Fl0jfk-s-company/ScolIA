import Foundation

// MARK: Demandes à l'établissement (socle N1) : guichet, mes demandes, ma file, HSE et copies à décider
// Miroir de `Demandes.kt`. Un membre du personnel dépose une demande simple au guichet, suit ses demandes et peut les annuler ;
// un traitant prend en charge dans sa file ; une direction décide des HSE (comptées en quarts d'heure) et valide les tirages de
// copies. Le serveur juge tout. Les natures à formulaire dédié et le détail du traitement restent sur le web. Lecture directe.

public struct NatureGuichet: Codable, Equatable, Sendable {
    public let code: String
    public let libelle: String
    public let motsCles: [String]
    public let eleveRequis: Bool
    public let roleTraitant: String?
    public let messageAccueil: String?
    public let delaiTraitementJours: Int
    /// Lien du formulaire dédié (web) : la nature ne se dépose pas depuis ici.
    public let formulaire: String?
    /// Le serveur exige des informations typées pour cette nature : elle se dépose sur le web.
    public let champsObligatoires: Bool
    public let champs: [ChampGuichet]?

    public init(code: String, libelle: String, motsCles: [String] = [], eleveRequis: Bool = false, roleTraitant: String? = nil, messageAccueil: String? = nil, delaiTraitementJours: Int = 0, formulaire: String? = nil, champsObligatoires: Bool = false, champs: [ChampGuichet]? = nil) {
        self.champs = champs
        self.code = code; self.libelle = libelle; self.motsCles = motsCles; self.eleveRequis = eleveRequis; self.roleTraitant = roleTraitant
        self.messageAccueil = messageAccueil; self.delaiTraitementJours = delaiTraitementJours; self.formulaire = formulaire; self.champsObligatoires = champsObligatoires
    }
}

/// Une information demandée par la démarche (liste fermée, date, oui/non…).
public struct ChampGuichet: Codable, Equatable, Sendable {
    public let code: String
    public let genre: String
    public let obligatoire: Bool
    public let options: [String]
}

/// Valeur typée envoyée au serveur : `{"type": "code", "valeur": "gene"}`.
public struct ValeurDepot: Codable, Equatable, Sendable {
    public let type: String
    public let valeur: ValeurJSON
}

public enum ValeurJSON: Codable, Equatable, Sendable {
    case texte(String), entier(Int), booleen(Bool)
    public func encode(to encoder: Encoder) throws {
        var c = encoder.singleValueContainer()
        switch self {
        case .texte(let t): try c.encode(t)
        case .entier(let n): try c.encode(n)
        case .booleen(let b): try c.encode(b)
        }
    }
    public init(from decoder: Decoder) throws {
        let c = try decoder.singleValueContainer()
        if let b = try? c.decode(Bool.self) { self = .booleen(b) }
        else if let n = try? c.decode(Int.self) { self = .entier(n) }
        else { self = .texte(try c.decode(String.self)) }
    }
}

public struct ChampDepot: Codable, Equatable, Sendable {
    public let champ: String
    public let valeur: ValeurDepot
}

public struct MessageDemande: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let le: String
    public let auteur: String
    public let interne: Bool
    public let texte: String?
}

public struct DossierDemande: Codable, Equatable, Sendable {
    public let id: String
    public let numero: String
    public let nature: String
    public let statut: String
    public let objet: String?
    public let texte: String?
    public let demandeur: String?
    public let messages: [MessageDemande]
    public let coteService: Bool
    public let peutRepondre: Bool
}

struct NouveauMessageBody: Codable { let texte: String; let interne: Bool }

public struct RaccourciGuichet: Codable, Equatable, Sendable {
    public let code: String
    public let libelle: String
    public let lien: String
}

public struct GuichetDemandes: Codable, Equatable, Sendable {
    public let natures: [NatureGuichet]
    public let raccourcis: [RaccourciGuichet]
    public let signalementGrave: String
    public let numerosUrgence: [String]

    public init(natures: [NatureGuichet] = [], raccourcis: [RaccourciGuichet] = [], signalementGrave: String = "", numerosUrgence: [String] = []) {
        self.natures = natures; self.raccourcis = raccourcis; self.signalementGrave = signalementGrave; self.numerosUrgence = numerosUrgence
    }
}

public struct DemandeGuichet: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let numero: String
    public let natureCode: String
    public let statut: String
    public let issue: String?
    public let objet: String?
    public let deposeLe: String?
    public let closLe: String?
    public let version: Int

    public init(id: String, numero: String, natureCode: String, statut: String, issue: String? = nil, objet: String? = nil, deposeLe: String? = nil, closLe: String? = nil, version: Int = 0) {
        self.id = id; self.numero = numero; self.natureCode = natureCode; self.statut = statut; self.issue = issue
        self.objet = objet; self.deposeLe = deposeLe; self.closLe = closLe; self.version = version
    }
}

public struct DemandeFile: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let numero: String
    public let natureCode: String
    public let statut: String
    public let confidentialite: String
    public let urgence: String
    public let objet: String?
    public let deposeLe: String?
    public let prise: Bool
    public let version: Int

    public init(id: String, numero: String, natureCode: String, statut: String, confidentialite: String = "C0", urgence: String = "normale", objet: String? = nil, deposeLe: String? = nil, prise: Bool = false, version: Int = 0) {
        self.id = id; self.numero = numero; self.natureCode = natureCode; self.statut = statut; self.confidentialite = confidentialite
        self.urgence = urgence; self.objet = objet; self.deposeLe = deposeLe; self.prise = prise; self.version = version
    }
}

public struct EtatDemande: Codable, Equatable, Sendable {
    public let id: String
    public let numero: String
    public let statut: String
    public let version: Int
}

public struct DepotDemandeBody: Codable, Equatable, Sendable {
    public let natureCode: String
    public let objet: String
    public let texte: String?
    public let valeurs: [ChampDepot]?

    public init(natureCode: String, objet: String, texte: String? = nil, valeurs: [ChampDepot]? = nil) {
        self.natureCode = natureCode; self.objet = objet; self.texte = texte; self.valeurs = valeurs
    }
}

struct GesteDemandeBody: Codable { let version: Int }

public struct LigneHse: Codable, Equatable, Identifiable, Sendable {
    public let demandeId: String
    public let numero: String
    public let statut: String
    public let motif: String
    public let volumeDemandeQuarts: Int
    public let volumeAccordeQuarts: Int?
    public let faitQuarts: Int64
    public let transmisQuarts: Int64
    public let decision: String?
    public let periodeAu: String
    public var id: String { demandeId }

    public init(demandeId: String, numero: String, statut: String, motif: String, volumeDemandeQuarts: Int, volumeAccordeQuarts: Int? = nil, faitQuarts: Int64 = 0, transmisQuarts: Int64 = 0, decision: String? = nil, periodeAu: String = "") {
        self.demandeId = demandeId; self.numero = numero; self.statut = statut; self.motif = motif; self.volumeDemandeQuarts = volumeDemandeQuarts
        self.volumeAccordeQuarts = volumeAccordeQuarts; self.faitQuarts = faitQuarts; self.transmisQuarts = transmisQuarts
        self.decision = decision; self.periodeAu = periodeAu
    }
}

public struct EnveloppeHse: Codable, Equatable, Sendable {
    public let saisie: Bool
    public let totalQuarts: Int64
    public let engageQuarts: Int64
    public let faitQuarts: Int64
    public let restantQuarts: Int64

    public init(saisie: Bool = false, totalQuarts: Int64 = 0, engageQuarts: Int64 = 0, faitQuarts: Int64 = 0, restantQuarts: Int64 = 0) {
        self.saisie = saisie; self.totalQuarts = totalQuarts; self.engageQuarts = engageQuarts; self.faitQuarts = faitQuarts; self.restantQuarts = restantQuarts
    }
}

public struct DecisionHseBody: Codable, Equatable, Sendable {
    public let decision: String
    public let volumeQuarts: Int?
    public let motif: String?
    public let confirmerDepassement: Bool
    public let motifDepassement: String?
    public let version: Int

    public init(decision: String, volumeQuarts: Int? = nil, motif: String? = nil, confirmerDepassement: Bool = false, motifDepassement: String? = nil, version: Int) {
        self.decision = decision; self.volumeQuarts = volumeQuarts; self.motif = motif
        self.confirmerDepassement = confirmerDepassement; self.motifDepassement = motifDepassement; self.version = version
    }

    public func avecVersion(_ v: Int) -> DecisionHseBody {
        DecisionHseBody(decision: decision, volumeQuarts: volumeQuarts, motif: motif, confirmerDepassement: confirmerDepassement, motifDepassement: motifDepassement, version: v)
    }
}

public struct ResultatDecisionHse: Codable, Equatable, Sendable {
    public let decision: String
    public let volumeAccordeQuarts: Int
    public let seancesTransmises: Int
    public let depassementEnveloppe: Bool
}

public struct LigneCopies: Codable, Equatable, Identifiable, Sendable {
    public let demandeId: String
    public let numero: String
    public let etat: String
    public let format: String
    public let couleur: Bool
    public let rectoVerso: Bool
    public let agrafage: Bool
    public let copiesTotal: Int
    public let exemplairesTotal: Int
    public let pourLe: String
    public let avertissementDelai: Bool
    public let demandeurNom: String?
    public let retraitLieu: String?
    public var id: String { demandeId }

    public init(demandeId: String, numero: String, etat: String, format: String = "", couleur: Bool = false, rectoVerso: Bool = false, agrafage: Bool = false, copiesTotal: Int = 0, exemplairesTotal: Int = 0, pourLe: String = "", avertissementDelai: Bool = false, demandeurNom: String? = nil, retraitLieu: String? = nil) {
        self.demandeId = demandeId; self.numero = numero; self.etat = etat; self.format = format; self.couleur = couleur; self.rectoVerso = rectoVerso
        self.agrafage = agrafage; self.copiesTotal = copiesTotal; self.exemplairesTotal = exemplairesTotal; self.pourLe = pourLe
        self.avertissementDelai = avertissementDelai; self.demandeurNom = demandeurNom; self.retraitLieu = retraitLieu
    }
}

struct ValidationCopiesBody: Codable { let accepter: Bool; let note: String? }

public extension Module {
    static let demandes = Module(id: "demandes", titre: "Demandes", ordre: 165, symbole: "doc.text")
    static let demandesAValider = Module(id: "demandesAValider", titre: "Demandes à valider", ordre: 166, symbole: "checkmark.seal")
}

public enum Demandes {
    /// Déposer ou traiter : le serveur juge la file, la nature et la confidentialité.
    public static let declaration = DeclarationModule(.demandes, priorite: 14) { c in
        c.profil == .personnel && (c.a("demandes.deposer") || c.a("demandes.traiter"))
    }

    public static let maxObjet = 140
    public static let maxTexte = 2000

    public static func libelleStatut(_ s: String) -> String {
        switch s {
        case "brouillon": return "Brouillon"
        case "deposee": return "Déposée"
        case "prise": return "Prise en charge"
        case "en_attente_demandeur": return "Une réponse de votre part est attendue"
        case "en_attente_tiers": return "En attente d'un tiers"
        case "en_validation": return "En validation"
        case "traitee": return "Traitée"
        case "close": return "Close"
        case "rouverte": return "Rouverte"
        case "annulee": return "Annulée"
        default: return s
        }
    }

    public static func titre(_ d: DemandeGuichet) -> String { "\(d.numero) · \(d.objet ?? "Sans objet")" }

    public static func detail(_ d: DemandeGuichet) -> String {
        var s = libelleStatut(d.statut)
        if let i = d.issue { s += " · " + i.replacingOccurrences(of: "_", with: " ") }
        if let l = d.deposeLe { s += " · déposée le " + date(l) }
        return s
    }

    /// `2027-03-08T10:15:00Z` → `08/03/2027` (date du serveur, sans fuseau : lecture simple).
    public static func date(_ iso: String) -> String {
        let p = iso.prefix(10).split(separator: "-")
        guard p.count == 3, p[0].count == 4 else { return iso }
        return "\(p[2])/\(p[1])/\(p[0])"
    }

    private static func ouverte(_ s: String) -> Bool { !["traitee", "close", "annulee"].contains(s) }

    private static func rang(_ s: String) -> Int {
        if s == "en_attente_demandeur" { return 0 }
        return ouverte(s) ? 1 : 2
    }

    /// À agir d'abord : celles qui attendent le demandeur, puis les ouvertes, puis les closes (ordre du serveur conservé).
    public static func ordonner(_ l: [DemandeGuichet]) -> [DemandeGuichet] {
        l.enumerated().sorted { a, b in
            let (ra, rb) = (rang(a.element.statut), rang(b.element.statut))
            return ra != rb ? ra < rb : a.offset < b.offset
        }.map(\.element)
    }

    public static func annulable(_ d: DemandeGuichet) -> Bool { ["brouillon", "deposee"].contains(d.statut) }

    public static func nomsDeposables(_ g: GuichetDemandes) -> [NatureGuichet] { g.natures.filter { deposable($0) } }
    public static func surLeWeb(_ g: GuichetDemandes) -> [NatureGuichet] { g.natures.filter { !deposable($0) } }

    private static func deposable(_ n: NatureGuichet) -> Bool {
        n.formulaire == nil && !n.eleveRequis && (!n.champsObligatoires || (n.champs ?? []).contains { $0.obligatoire })
    }

    public static func libelleChamp(_ code: String) -> String {
        switch code {
        case "gravite": return "Gravité"
        case "date_constat", "constate_le": return "Constaté le (AAAA-MM-JJ)"
        case "lieu": return "Lieu"
        case "suggestions": return "Suggestions"
        case "signe": return "Je signe cette fiche"
        case "type_demande": return "Type de demande"
        case "type_attestation": return "Type d'attestation"
        default: return enMots(code)
        }
    }

    public static func enMots(_ code: String) -> String {
        let t = code.replacingOccurrences(of: "_", with: " ")
        return t.prefix(1).uppercased() + t.dropFirst()
    }

    /// La saisie d'un champ en valeur typée ; `nil` si vide ou illisible.
    public static func valeur(_ c: ChampGuichet, _ saisie: String) -> ValeurDepot? {
        let t = saisie.trimmingCharacters(in: .whitespacesAndNewlines)
        if t.isEmpty { return nil }
        func forme(_ motif: String) -> Bool { t.range(of: motif, options: .regularExpression) != nil }
        switch c.genre {
        case "entier": return Int(t).map { ValeurDepot(type: "entier", valeur: .entier($0)) }
        case "date": return forme("^\\d{4}-\\d{2}-\\d{2}$") ? ValeurDepot(type: "date", valeur: .texte(t)) : nil
        case "heure": return forme("^\\d{2}:\\d{2}$") ? ValeurDepot(type: "heure", valeur: .texte(t + ":00")) : nil
        case "oui_non": return ValeurDepot(type: "bool", valeur: .booleen(t == "oui"))
        case "liste": return ValeurDepot(type: "code", valeur: .texte(t))
        default: return ValeurDepot(type: "texte", valeur: .texte(t))
        }
    }

    public static func descriptionNature(_ n: NatureGuichet) -> String {
        var s = ""
        if let m = n.messageAccueil, !m.trimmingCharacters(in: .whitespaces).isEmpty { s += m + " " }
        if n.delaiTraitementJours > 0 { s += "Délai habituel : \(n.delaiTraitementJours) jour(s)." }
        return s.trimmingCharacters(in: .whitespaces)
    }

    public static func corps(nature: NatureGuichet?, objet: String, texte: String, saisies: [String: String] = [:]) -> DepotDemandeBody? {
        let o = objet.trimmingCharacters(in: .whitespacesAndNewlines)
        let t = texte.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let n = nature, deposable(n), !o.isEmpty, o.count <= maxObjet, t.count <= maxTexte else { return nil }
        var valeurs: [ChampDepot] = []
        for c in n.champs ?? [] {
            let s = saisies[c.code] ?? ""
            if let v = valeur(c, s) {
                valeurs.append(ChampDepot(champ: c.code, valeur: v))
            } else if c.obligatoire || !s.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                return nil
            }
        }
        return DepotDemandeBody(natureCode: n.code, objet: o, texte: t.isEmpty ? nil : t, valeurs: valeurs.isEmpty ? nil : valeurs)
    }

    public static func titreFile(_ d: DemandeFile) -> String { "\(d.numero) · \(d.objet ?? "Sans objet")" }

    public static func detailFile(_ d: DemandeFile) -> String {
        var s = libelleStatut(d.statut)
        if d.urgence != "normale" { s += " · " + (d.urgence == "securite" ? "SÉCURITÉ" : "urgence haute") }
        if d.confidentialite != "C0" { s += " · confidentiel" }
        s += d.prise ? " · prise en charge" : " · à prendre"
        if let l = d.deposeLe { s += " · " + date(l) }
        return s
    }

    public static func prenable(_ d: DemandeFile) -> Bool { !d.prise && ["deposee", "rouverte"].contains(d.statut) }

    private static func rangFile(_ d: DemandeFile) -> Int {
        if d.urgence == "securite" { return 0 }
        if d.urgence == "haute" { return 1 }
        return d.prise ? 3 : 2
    }

    /// Sécurité d'abord, puis urgence haute, puis à prendre ; ordre du serveur conservé à égalité.
    public static func ordonnerFile(_ l: [DemandeFile]) -> [DemandeFile] {
        l.enumerated().sorted { a, b in
            let (ra, rb) = (rangFile(a.element), rangFile(b.element))
            return ra != rb ? ra < rb : a.offset < b.offset
        }.map(\.element)
    }

    public static func questionAnnuler(_ d: DemandeGuichet) -> String { "Annuler la demande \(d.numero) ?" }
    public static func questionPrendre(_ d: DemandeFile) -> String { "Prendre en charge la demande \(d.numero) ?" }

    public static let messageCoupure = "La connexion a échoué : le geste n'est peut-être pas enregistré. Actualisez la liste avant de recommencer."
    public static let avertissementUrgence = "En cas de danger immédiat, appelez les secours : ce guichet n'est pas surveillé en continu."
    public static let versionIntrouvable = "Cette demande n'est plus dans votre file : actualisez la liste avant de décider."

    public static func intention(_ geste: String, _ id: String) -> String { "demande-\(geste):\(id)" }
    public static func intentionDepot(_ b: DepotDemandeBody) -> String { "demande-depot:\(b.natureCode):\(b.objet)" }
}

/// Décisions sur les HSE et les tirages de copies (direction, responsables de validation).
public enum DemandesAValider {
    public static let declaration = DeclarationModule(.demandesAValider, priorite: 14) { c in
        c.profil == .personnel && (c.a("demandes.hse.decider") || c.a("demandes.repro.valider"))
    }

    public static let maxMotif = 300

    /// Motifs de refus ou d'accord partiel : les codes du serveur (jamais de texte libre).
    public static let motifsDecision: [(code: String, libelle: String)] = [
        ("budget", "Budget"), ("pas_besoin", "Pas de besoin"), ("hors_perimetre", "Hors périmètre"),
        ("volume_excessif", "Volume excessif"), ("autre", "Autre"),
    ]

    public static func libelleMotif(_ code: String) -> String { motifsDecision.first { $0.code == code }?.libelle ?? code }

    /// 1 quart = 15 minutes : `6` → « 1 h 30 ».
    public static func duree(_ quarts: Int64) -> String {
        let m = quarts * 15
        let (h, r) = (m / 60, m % 60)
        if h == 0 { return "\(r) min" }
        if r == 0 { return "\(h) h" }
        return "\(h) h " + String(format: "%02d", Int(r))
    }

    /// `1,5` ou `1.5` (heures) → 6 quarts ; `nil` si illisible, nul ou pas multiple de 15 minutes.
    public static func quartsDepuisHeures(_ saisie: String) -> Int? {
        let t = saisie.trimmingCharacters(in: .whitespaces).replacingOccurrences(of: ",", with: ".")
        guard t.range(of: #"^\d{1,3}(\.\d{1,2})?$"#, options: .regularExpression) != nil, let h = Double(t) else { return nil }
        let q = (h * 4).rounded()
        guard q > 0, abs(q / 4 - h) < 1e-9 else { return nil }
        return Int(q)
    }

    public static func titreHse(_ l: LigneHse) -> String { "\(l.numero) · \(libelleMotif(l.motif))" }

    public static func detailHse(_ l: LigneHse) -> String {
        var s = "Demandé : " + duree(Int64(l.volumeDemandeQuarts))
        if let a = l.volumeAccordeQuarts { s += " · accordé : " + duree(Int64(a)) }
        if l.faitQuarts > 0 { s += " · fait : " + duree(l.faitQuarts) }
        if !l.periodeAu.isEmpty { s += " · jusqu'au " + Demandes.date(l.periodeAu) }
        return s
    }

    public static func resumeEnveloppe(_ e: EnveloppeHse) -> String {
        e.saisie ? "Enveloppe : \(duree(e.totalQuarts)) · engagé \(duree(e.engageQuarts)) · restant \(duree(e.restantQuarts))" : "Aucune enveloppe saisie pour cette année."
    }

    /// Le volume décidé (demandé, ou accordé en cas d'accord partiel) dépasse ce qui reste de l'enveloppe : confirmation et motif exigés.
    public static func depasse(_ l: LigneHse, _ e: EnveloppeHse?, volumeAccordeQuarts: Int? = nil) -> Bool {
        guard let e = e, e.saisie else { return false }
        return Int64(volumeAccordeQuarts ?? l.volumeDemandeQuarts) > e.restantQuarts + Int64(l.volumeAccordeQuarts ?? 0)
    }

    /// `motifCode` : un code de `motifsDecision` (refus, accord partiel) ; `motifDepassement` : texte libre, seulement si l'enveloppe est dépassée.
    public static func decision(code: String, version: Int, motifCode: String?, volume: String, depasse: Bool, volumeDemande: Int, motifDepassement: String = "") -> DecisionHseBody? {
        let md = motifDepassement.trimmingCharacters(in: .whitespacesAndNewlines)
        // Un refus n'engage aucune heure : il ne peut pas dépasser l'enveloppe.
        let dep = depasse && code != "refusee"
        if md.count > maxMotif || (dep && md.isEmpty) { return nil }
        let mdEnvoye: String? = dep ? md : nil
        let codeOk = motifCode.map { c in motifsDecision.contains { $0.code == c } } ?? false
        switch code {
        case "accordee":
            return DecisionHseBody(decision: "accordee", confirmerDepassement: dep, motifDepassement: mdEnvoye, version: version)
        case "refusee":
            return codeOk ? DecisionHseBody(decision: "refusee", motif: motifCode, version: version) : nil
        case "accordee_partiellement":
            guard let q = quartsDepuisHeures(volume), codeOk, q < volumeDemande else { return nil }
            return DecisionHseBody(decision: "accordee_partiellement", volumeQuarts: q, motif: motifCode, confirmerDepassement: dep, motifDepassement: mdEnvoye, version: version)
        default:
            return nil
        }
    }

    public static func libelleEtatCopies(_ e: String) -> String {
        switch e {
        case "a_valider": return "À valider"
        case "a_imprimer": return "À imprimer"
        case "en_impression": return "En impression"
        case "prete": return "Prête"
        case "refusee": return "Refusée"
        case "retiree": return "Retirée"
        default: return e
        }
    }

    public static func titreCopies(_ l: LigneCopies) -> String { l.numero + (l.demandeurNom.map { " · \($0)" } ?? "") }

    public static func detailCopies(_ l: LigneCopies) -> String {
        var s = "\(l.copiesTotal) copie(s) \(l.format)" + (l.couleur ? " couleur" : " noir et blanc")
        if l.rectoVerso { s += " · recto verso" }
        if l.agrafage { s += " · agrafé" }
        if !l.pourLe.isEmpty { s += " · pour le " + Demandes.date(l.pourLe) }
        if l.avertissementDelai { s += " · délai court" }
        return s
    }

    /// Un refus de tirage s'accompagne d'une note (300 caractères au plus) ; pour une validation elle est facultative.
    public static func noteCopies(_ note: String, accepter: Bool) -> Bool {
        let n = note.trimmingCharacters(in: .whitespacesAndNewlines)
        return n.count <= maxMotif && (accepter || !n.isEmpty)
    }

    public static func questionHse(_ l: LigneHse, _ libelle: String) -> String { "\(libelle) la demande d'HSE \(l.numero) ?" }
    public static func questionCopies(_ l: LigneCopies, accepter: Bool) -> String { (accepter ? "Valider" : "Refuser") + " le tirage \(l.numero) ?" }

    public static let messageCoupure = Demandes.messageCoupure
    public static let sansDroit = "Cette liste est réservée aux personnes qui décident des HSE ou valident les copies."

    public static func intention(_ geste: String, _ id: String, motif: String = "") -> String { "validation-\(geste):\(id):\(motif)" }
}

public extension ApiClient {
    func guichetDemandes() async throws -> GuichetDemandes { try await get("/demandes/guichet") }
    func mesDemandes() async throws -> [DemandeGuichet] { try await get("/demandes/mes") }
    func maFileDemandes() async throws -> [DemandeFile] { try await get("/demandes/file") }
    func demandeDetail(_ id: String) async throws -> DemandeGuichet { try await get("/demandes/\(seg(id))") }

    func dossierDemande(_ id: String) async throws -> DossierDemande { try await get("/demandes/\(seg(id))/dossier") }

    func ecrireDansDemande(_ id: String, texte: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/demandes/\(seg(id))/messages", corps: try Self.encodeur.encode(NouveauMessageBody(texte: texte, interne: false)), cle: cle)
    }

    func deposerDemande(_ corps: DepotDemandeBody, cle: String? = nil) async throws -> EtatDemande {
        try decoder(try await envoyer("POST", "/demandes", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func annulerDemande(_ id: String, version: Int, cle: String? = nil) async throws -> EtatDemande {
        try decoder(try await envoyer("POST", "/demandes/\(seg(id))/annuler", corps: try Self.encodeur.encode(GesteDemandeBody(version: version)), cle: cle))
    }

    func prendreDemandeFile(_ id: String, version: Int, cle: String? = nil) async throws -> EtatDemande {
        try decoder(try await envoyer("POST", "/demandes/\(seg(id))/prendre", corps: try Self.encodeur.encode(GesteDemandeBody(version: version)), cle: cle))
    }

    func hseADecider() async throws -> [LigneHse] { try await get("/demandes/hse/a-decider") }
    func enveloppeHse() async throws -> EnveloppeHse { try await get("/demandes/hse/enveloppe") }

    func deciderHse(_ id: String, _ corps: DecisionHseBody, cle: String? = nil) async throws -> ResultatDecisionHse {
        try decoder(try await envoyer("POST", "/demandes/hse/\(seg(id))/decider", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func copiesAValider() async throws -> [LigneCopies] { try await get("/demandes/copies/a-valider") }

    func validerCopies(_ id: String, accepter: Bool, note: String?, cle: String? = nil) async throws -> EtatDemande {
        let n = note?.trimmingCharacters(in: .whitespacesAndNewlines)
        let corps = ValidationCopiesBody(accepter: accepter, note: (n?.isEmpty ?? true) ? nil : n)
        return try decoder(try await envoyer("POST", "/demandes/copies/\(seg(id))/valider", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    /// Versions des demandes de « Ma file », lues avec la liste : on décide sur ce que la personne a sous les yeux (409 si cela a changé).
    func versionsFileDemandes() async throws -> [String: Int] {
        Dictionary(try await maFileDemandes().map { ($0.id, $0.version) }, uniquingKeysWith: { _, dernier in dernier })
    }
}
