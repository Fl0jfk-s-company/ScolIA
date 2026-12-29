import Foundation

// MARK: Comptabilité (socle 48, lot CG3) : demandes d'achat, créer et valider depuis le mobile (CGA-150, CGA-156)
// Miroir de `DemandesAchat.kt`. Un membre du personnel crée une demande courte, la soumet, suit son état ; un responsable voit
// celles de son pôle avec les contrôles (disponible, dépassement, doublon probable, devis) et valide, refuse ou renvoie. Le
// serveur juge tout : droit `achats.demander` / `achats.valider` / `budget.voter`, jamais sa propre demande, niveau requis,
// motifs obligatoires. Montants en centimes entiers. Catalogue, devis joints, commandes et réception restent sur le web.
// Lecture directe, aucune copie hors ligne.

public struct DemandeAchat: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let numero: String
    public let objet: String
    /// `brouillon`, `soumise`, `a_completer`, `validee`, `refusee`, `commandee`, `close` ou `annulee`.
    public let etat: String
    public let totalTtcCentimes: Int64
    /// Prochaine étape attendue : `responsable` ou `direction`.
    public let etapeAttendue: String?
    public let depassement: Bool
    public let motifDecision: String?
    public let dateSouhaitee: String?
    public let nbDevis: Int64
    public let fournisseurSuggere: String?
    public let lieuLivraison: String?
    public let justification: String?

    public init(id: String, numero: String, objet: String, etat: String, totalTtcCentimes: Int64 = 0, etapeAttendue: String? = nil, depassement: Bool = false, motifDecision: String? = nil, dateSouhaitee: String? = nil, nbDevis: Int64 = 0, fournisseurSuggere: String? = nil, lieuLivraison: String? = nil, justification: String? = nil) {
        self.id = id; self.numero = numero; self.objet = objet; self.etat = etat; self.totalTtcCentimes = totalTtcCentimes
        self.etapeAttendue = etapeAttendue; self.depassement = depassement; self.motifDecision = motifDecision
        self.dateSouhaitee = dateSouhaitee; self.nbDevis = nbDevis; self.fournisseurSuggere = fournisseurSuggere
        self.lieuLivraison = lieuLivraison; self.justification = justification
    }
}

public struct LigneDemandeAchat: Codable, Equatable, Sendable {
    public let designation: String
    public let quantite: Int
    public let unite: String
    public let puHtCentimes: Int64
    public let totalHtCentimes: Int64

    public init(designation: String, quantite: Int, unite: String = "", puHtCentimes: Int64 = 0, totalHtCentimes: Int64 = 0) {
        self.designation = designation; self.quantite = quantite; self.unite = unite
        self.puHtCentimes = puHtCentimes; self.totalHtCentimes = totalHtCentimes
    }
}

public struct ValidationAchat: Codable, Equatable, Sendable {
    public let etape: String
    public let decision: String
    public let le: String
    public let motif: String?

    public init(etape: String, decision: String, le: String, motif: String? = nil) {
        self.etape = etape; self.decision = decision; self.le = le; self.motif = motif
    }
}

public struct DisponibleCompteAchat: Codable, Equatable, Sendable {
    public let compteNumero: String
    public let compteLibelle: String
    public let budgete: Bool
    public let disponibleApresCentimes: Int64

    public init(compteNumero: String, compteLibelle: String, budgete: Bool = true, disponibleApresCentimes: Int64 = 0) {
        self.compteNumero = compteNumero; self.compteLibelle = compteLibelle; self.budgete = budgete
        self.disponibleApresCentimes = disponibleApresCentimes
    }
}

public struct ControleAchat: Codable, Equatable, Sendable {
    public let disponibles: [DisponibleCompteAchat]
    public let depassement: Bool
    public let doublonProbable: String?
    public let devisRequis: Bool
    public let devisFournis: Int64
    public let seuilDevisCentimes: Int64
    public let niveauRequis: String

    public init(disponibles: [DisponibleCompteAchat] = [], depassement: Bool = false, doublonProbable: String? = nil, devisRequis: Bool = false, devisFournis: Int64 = 0, seuilDevisCentimes: Int64 = 0, niveauRequis: String = "responsable") {
        self.disponibles = disponibles; self.depassement = depassement; self.doublonProbable = doublonProbable
        self.devisRequis = devisRequis; self.devisFournis = devisFournis; self.seuilDevisCentimes = seuilDevisCentimes
        self.niveauRequis = niveauRequis
    }
}

public struct DemandeAchatDetail: Codable, Equatable, Sendable {
    public let demande: DemandeAchat
    public let lignes: [LigneDemandeAchat]
    public let validations: [ValidationAchat]
    public let controles: ControleAchat
}

/// Catégorie d'achat (porte le compte d'imputation) : le serveur en exige une, ou un compte, pour chaque ligne.
public struct CategorieAchat: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let code: String
    public let libelle: String
    public let actif: Bool

    public init(id: String, code: String, libelle: String, actif: Bool = true) {
        self.id = id; self.code = code; self.libelle = libelle; self.actif = actif
    }
}

public struct LigneDemandeAchatBody: Codable, Equatable, Sendable {
    public let designation: String
    public let quantite: Int
    public let puHtCentimes: Int64
    public let categorieCode: String?

    public init(designation: String, quantite: Int, puHtCentimes: Int64, categorieCode: String? = nil) {
        self.designation = designation; self.quantite = quantite; self.puHtCentimes = puHtCentimes; self.categorieCode = categorieCode
    }
}

public struct CreerDemandeAchatBody: Codable, Equatable, Sendable {
    public let objet: String
    public let fournisseurSuggere: String?
    public let lieuLivraison: String?
    public let justification: String?
    public let lignes: [LigneDemandeAchatBody]

    public init(objet: String, fournisseurSuggere: String? = nil, lieuLivraison: String? = nil, justification: String? = nil, lignes: [LigneDemandeAchatBody]) {
        self.objet = objet; self.fournisseurSuggere = fournisseurSuggere; self.lieuLivraison = lieuLivraison
        self.justification = justification; self.lignes = lignes
    }
}

/// Ajout d'un article à une demande partagée d'une discipline (ou à la sienne).
public struct AjouterLigneAchatBody: Codable, Equatable, Sendable {
    public let ligne: LigneDemandeAchatBody
    public init(ligne: LigneDemandeAchatBody) { self.ligne = ligne }
}

/// La réponse (partage de la demande) n'est pas affichée : l'écran relit le détail.
struct IgnoreAchat: Decodable {}

struct DecisionAchatBody: Codable { let motif: String? }

public extension Module {
    static let demandesAchat = Module(id: "demandesAchat", titre: "Demandes d'achat", ordre: 155, symbole: "cart")
}

public enum DemandesAchat {
    /// Demandeur, responsable de pôle ou direction : le serveur juge chaque geste.
    public static let declaration = DeclarationModule(.demandesAchat, priorite: 14) { c in
        c.profil == .personnel && (c.a("achats.demander") || c.a("achats.valider") || c.a("budget.voter"))
    }

    // Bornes du serveur (`comptabilite_demandes.rs`) : au-delà, le geste est refusé après la saisie.
    public static let maxObjet = 200
    public static let maxFournisseur = 160
    public static let maxLieu = 120
    public static let maxJustification = 500
    public static let maxMotif = 300
    public static let maxQuantite = 9999

    /// `12,5` ou `12.50` → 1250 centimes ; `nil` si illisible, négatif ou à plus de deux décimales.
    public static func centimes(_ saisie: String) -> Int64? {
        let t = saisie.trimmingCharacters(in: .whitespaces).replacingOccurrences(of: ",", with: ".").replacingOccurrences(of: " ", with: "")
        guard t.range(of: #"^\d{1,9}(\.\d{1,2})?$"#, options: .regularExpression) != nil else { return nil }
        let p = t.split(separator: ".", omittingEmptySubsequences: false)
        let entier = Int64(p[0]) ?? 0
        var dec = p.count > 1 ? String(p[1]) : ""
        while dec.count < 2 { dec += "0" }
        return entier * 100 + (Int64(dec) ?? 0)
    }

    /// `1250` → « 12,50 € ».
    public static func euros(_ centimes: Int64) -> String {
        let a = centimes < 0 ? -centimes : centimes
        return (centimes < 0 ? "-" : "") + "\(a / 100),\(String(format: "%02d", Int(a % 100))) €"
    }

    public static func libelleEtat(_ e: String) -> String {
        switch e {
        case "brouillon": return "Brouillon"
        case "soumise": return "En attente de validation"
        case "a_completer": return "À compléter"
        case "validee": return "Validée"
        case "refusee": return "Refusée"
        case "commandee": return "Commandée"
        case "close": return "Close"
        case "annulee": return "Annulée"
        default: return e
        }
    }

    public static func libelleEtape(_ e: String?) -> String {
        switch e {
        case "responsable": return "responsable"
        case "direction": return "direction"
        default: return ""
        }
    }

    public static func titre(_ d: DemandeAchat) -> String { "\(d.numero) · \(d.objet)" }

    public static func detail(_ d: DemandeAchat) -> String {
        var s = "\(libelleEtat(d.etat)) · \(euros(d.totalTtcCentimes)) TTC"
        if d.etat == "soumise", !libelleEtape(d.etapeAttendue).isEmpty { s += " · chez le \(libelleEtape(d.etapeAttendue))" }
        if d.depassement { s += " · dépasse le disponible" }
        return s
    }

    private static func rang(_ e: String) -> Int {
        switch e {
        case "a_completer": return 0
        case "brouillon": return 1
        case "soumise": return 2
        default: return 3
        }
    }

    /// À agir d'abord : à compléter, brouillons, puis le reste dans l'ordre du serveur (le plus récent d'abord).
    public static func ordonner(_ l: [DemandeAchat]) -> [DemandeAchat] {
        l.enumerated().sorted { a, b in
            let (ra, rb) = (rang(a.element.etat), rang(b.element.etat))
            return ra != rb ? ra < rb : a.offset < b.offset
        }.map(\.element)
    }

    public static func soumettable(_ d: DemandeAchat) -> Bool { d.etat == "brouillon" || d.etat == "a_completer" }
    public static func annulable(_ d: DemandeAchat) -> Bool { ["brouillon", "a_completer", "soumise"].contains(d.etat) }
    public static func decidable(_ d: DemandeAchat) -> Bool { d.etat == "soumise" }

    public static func motifRecevable(_ m: String) -> Bool {
        let t = m.trimmingCharacters(in: .whitespacesAndNewlines)
        return !t.isEmpty && t.count <= maxMotif
    }

    /// Le motif n'est exigé qu'à l'étape de la direction, sur un dépassement ; ailleurs il est facultatif.
    public static func motifObligatoireValider(_ d: DemandeAchat, _ c: ControleAchat) -> Bool {
        d.etapeAttendue == "direction" && (d.depassement || c.depassement)
    }

    public static func categoriesChoisissables(_ l: [CategorieAchat]) -> [CategorieAchat] { l.filter { $0.actif } }

    /// Avertissements du contrôle, dans l'ordre de gravité.
    public static func alertes(_ c: ControleAchat) -> [String] {
        var a: [String] = []
        if c.depassement {
            let pires = c.disponibles.filter { $0.budgete && $0.disponibleApresCentimes < 0 }
            let liste = pires.isEmpty ? "" : " : " + pires.map { "\($0.compteNumero) \(euros($0.disponibleApresCentimes))" }.joined(separator: ", ")
            a.append("Dépassement du disponible\(liste). La direction doit motiver sa validation.")
        }
        if let d = c.doublonProbable { a.append("Une demande récente ressemble à celle-ci : \(d).") }
        if c.devisRequis { a.append("Devis requis au-delà de \(euros(c.seuilDevisCentimes)) : \(c.devisFournis) fourni(s).") }
        if c.niveauRequis == "direction" { a.append("Validation de la direction requise.") }
        return a
    }

    public static func corps(objet: String, designation: String, quantite: String, prixHt: String, fournisseur: String, lieu: String, justification: String, categorie: String?) -> CreerDemandeAchatBody? {
        let o = objet.trimmingCharacters(in: .whitespacesAndNewlines)
        let des = designation.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !o.isEmpty, o.count <= maxObjet, !des.isEmpty, des.count <= maxObjet,
              let q = Int(quantite.trimmingCharacters(in: .whitespaces)), (1...maxQuantite).contains(q),
              let p = centimes(prixHt), p > 0,
              let cat = categorie, !cat.trimmingCharacters(in: .whitespaces).isEmpty,
              fournisseur.trimmingCharacters(in: .whitespacesAndNewlines).count <= maxFournisseur,
              lieu.trimmingCharacters(in: .whitespacesAndNewlines).count <= maxLieu,
              justification.trimmingCharacters(in: .whitespacesAndNewlines).count <= maxJustification else { return nil }
        func v(_ s: String) -> String? { let t = s.trimmingCharacters(in: .whitespacesAndNewlines); return t.isEmpty ? nil : t }
        return CreerDemandeAchatBody(objet: o, fournisseurSuggere: v(fournisseur), lieuLivraison: v(lieu), justification: v(justification), lignes: [LigneDemandeAchatBody(designation: des, quantite: q, puHtCentimes: p, categorieCode: cat)])
    }

    /// La ligne saisie, ou `nil` tant que la saisie est incomplète.
    public static func ligne(designation: String, quantite: String, prixHt: String, categorie: String?) -> AjouterLigneAchatBody? {
        let d = designation.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !d.isEmpty, d.count <= maxObjet, let q = Int(quantite.trimmingCharacters(in: .whitespaces)), (1...maxQuantite).contains(q),
              let p = centimes(prixHt), p > 0, let cat = categorie, !cat.isEmpty else { return nil }
        return AjouterLigneAchatBody(ligne: LigneDemandeAchatBody(designation: d, quantite: q, puHtCentimes: p, categorieCode: cat))
    }

    public static func questionSoumettre(_ d: DemandeAchat) -> String { "Soumettre la demande \(d.numero) (\(euros(d.totalTtcCentimes)) TTC) à validation ?" }
    public static func questionAnnuler(_ d: DemandeAchat) -> String { "Annuler la demande \(d.numero) ?" }
    public static func questionValider(_ d: DemandeAchat) -> String { "Valider la demande \(d.numero) (\(euros(d.totalTtcCentimes)) TTC) ?" }
    public static func questionRefuser(_ d: DemandeAchat) -> String { "Refuser la demande \(d.numero) ? Le demandeur est prévenu avec votre motif." }
    public static func questionRenvoyer(_ d: DemandeAchat) -> String { "Renvoyer la demande \(d.numero) au demandeur pour la compléter ?" }

    public static let messageCoupure = "La connexion a échoué : le geste n'est peut-être pas enregistré. Actualisez la liste avant de recommencer."
    public static let sansDroit = "Cette liste est réservée aux responsables de pôle et à la direction."

    public static func intention(_ geste: String, _ id: String, motif: String? = nil) -> String { "achat-\(geste):\(id):\(motif ?? "")" }
    public static func intentionCreer(_ b: CreerDemandeAchatBody) -> String {
        "achat-creer:\(b.objet):" + b.lignes.map { "\($0.designation)/\($0.quantite)/\($0.puHtCentimes)" }.joined(separator: ",")
    }
}

public extension ApiClient {
    func demandesAchat(portee: String) async throws -> [DemandeAchat] { try await get("/comptabilite/achats/demandes?portee=\(q(portee))") }

    func categoriesAchat() async throws -> [CategorieAchat] { try await get("/comptabilite/achats/categories") }

    func demandeAchat(_ id: String) async throws -> DemandeAchatDetail { try await get("/comptabilite/achats/demandes/\(seg(id))") }

    func creerDemandeAchat(_ corps: CreerDemandeAchatBody, cle: String? = nil) async throws -> DemandeAchatDetail {
        try decoder(try await envoyer("POST", "/comptabilite/achats/demandes", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func soumettreDemandeAchat(_ id: String, cle: String? = nil) async throws -> DemandeAchatDetail {
        try decoder(try await envoyer("POST", "/comptabilite/achats/demandes/\(seg(id))/soumettre", corps: Data("{}".utf8), cle: cle))
    }

    func ajouterLigneAchat(_ id: String, _ corps: AjouterLigneAchatBody, cle: String? = nil) async throws {
        let _: IgnoreAchat = try decoder(try await envoyer("POST", "/comptabilite/achats/demandes/\(seg(id))/lignes", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    private func decider(_ id: String, _ geste: String, _ motif: String?, _ cle: String?) async throws -> DemandeAchatDetail {
        let m = motif?.trimmingCharacters(in: .whitespacesAndNewlines)
        let corps = try Self.encodeur.encode(DecisionAchatBody(motif: (m?.isEmpty ?? true) ? nil : m))
        return try decoder(try await envoyer("POST", "/comptabilite/achats/demandes/\(seg(id))/\(geste)", corps: corps, cle: cle))
    }

    func validerDemandeAchat(_ id: String, motif: String? = nil, cle: String? = nil) async throws -> DemandeAchatDetail { try await decider(id, "valider", motif, cle) }
    func refuserDemandeAchat(_ id: String, motif: String, cle: String? = nil) async throws -> DemandeAchatDetail { try await decider(id, "refuser", motif, cle) }
    func renvoyerDemandeAchat(_ id: String, motif: String, cle: String? = nil) async throws -> DemandeAchatDetail { try await decider(id, "renvoyer", motif, cle) }
    func annulerDemandeAchat(_ id: String, motif: String, cle: String? = nil) async throws -> DemandeAchatDetail { try await decider(id, "annuler", motif, cle) }
}
