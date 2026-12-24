import Foundation

// MARK: Comptabilité (socle 48, lot CG6b) : notes de frais, photographier le ticket depuis le mobile (CG-M1)
// Miroir de `NotesFrais.kt`. Un agent photographie son ticket, saisit une dépense, soumet sa note et suit son état ; un valideur
// (`achats.valider`, direction) ouvre le justificatif, valide, refuse ou renvoie. Le serveur juge tout (droits, séparation des tâches,
// plafonds, antivirus du fichier). Trajets au barème kilométrique, plusieurs dépenses par note, comptabilisation et règlement restent
// sur le web. Montants en centimes entiers. Lecture directe, aucune copie hors ligne.

public struct NoteFrais: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let numero: String
    public let objet: String
    /// `brouillon`, `soumise`, `a_completer`, `validee`, `refusee`, `comptabilisee`, `payee` ou `annulee`.
    public let etat: String
    public let totalTtcCentimes: Int64
    public let nbLignes: Int
    public let etapeAttendue: String?
    public let motifDecision: String?

    public init(id: String, numero: String, objet: String, etat: String, totalTtcCentimes: Int64 = 0, nbLignes: Int = 0, etapeAttendue: String? = nil, motifDecision: String? = nil) {
        self.id = id; self.numero = numero; self.objet = objet; self.etat = etat; self.totalTtcCentimes = totalTtcCentimes
        self.nbLignes = nbLignes; self.etapeAttendue = etapeAttendue; self.motifDecision = motifDecision
    }
}

public struct LigneNoteFrais: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let dateDepense: String
    public let nature: String
    public let libelle: String
    public let montantTtcCentimes: Int64
    public let justificatifObjetId: String?

    public init(id: String, dateDepense: String, nature: String, libelle: String, montantTtcCentimes: Int64 = 0, justificatifObjetId: String? = nil) {
        self.id = id; self.dateDepense = dateDepense; self.nature = nature; self.libelle = libelle
        self.montantTtcCentimes = montantTtcCentimes; self.justificatifObjetId = justificatifObjetId
    }
}

public struct DecisionNoteFrais: Codable, Equatable, Sendable {
    public let etape: String
    public let decision: String
    public let motif: String?
}

public struct NoteFraisDetail: Codable, Equatable, Sendable {
    public let note: NoteFrais
    public let lignes: [LigneNoteFrais]
    public let decisions: [DecisionNoteFrais]
    public let alertes: [String]
}

public struct LigneNoteFraisBody: Codable, Equatable, Sendable {
    public let dateDepense: String
    public let nature: String
    public let libelle: String
    public let montantTtcCentimes: Int64
    public let tvaBp: Int
    public let justificatifObjetId: String?

    public init(dateDepense: String, nature: String, libelle: String, montantTtcCentimes: Int64, tvaBp: Int = 0, justificatifObjetId: String? = nil) {
        self.dateDepense = dateDepense; self.nature = nature; self.libelle = libelle
        self.montantTtcCentimes = montantTtcCentimes; self.tvaBp = tvaBp; self.justificatifObjetId = justificatifObjetId
    }
}

public struct CreerNoteFraisBody: Codable, Equatable, Sendable {
    public let objet: String
    public let lignes: [LigneNoteFraisBody]

    public init(objet: String, lignes: [LigneNoteFraisBody]) { self.objet = objet; self.lignes = lignes }
}

struct DeposerJustificatifBody: Codable { let nom: String; let contenuBase64: String }
struct DecisionNoteFraisBody: Codable { let motif: String? }

public struct JustificatifDepose: Codable, Equatable, Sendable {
    public let objetId: String
    public let nom: String
    public let mime: String
    public let tailleOctets: Int64
}

public struct LienJustificatif: Codable, Equatable, Sendable {
    public let url: String
    public let expiresAt: Int64
}

public extension Module {
    static let notesFrais = Module(id: "notesFrais", titre: "Notes de frais", ordre: 157, symbole: "receipt")
}

public enum NotesFrais {
    /// Agent (dépose) ou valideur (`achats.valider`, direction) : le serveur juge chaque geste.
    public static let declaration = DeclarationModule(.notesFrais) { c in
        c.profil == .personnel && (c.a("achats.demander") || c.a("achats.valider") || c.a("budget.voter"))
    }

    public static let prefixeChemins = "/comptabilite/notes-frais"
    public static let maxTexte = 500
    public static let maxLibelle = 200
    /// Le serveur refuse au-delà de 10 Mio (politique de fichiers) : on garde de la marge.
    public static let maxOctets = 8 * 1024 * 1024
    public static let coteMaxPhoto = 2000

    /// Natures de dépense connues du serveur (la nature kilométrique reste sur le web).
    public static let natures: [(code: String, libelle: String)] = [
        ("repas", "Repas"), ("transport", "Transport"), ("hebergement", "Hébergement"),
        ("peage_parking", "Péage, parking"), ("fournitures", "Fournitures"), ("autre", "Autre"),
    ]

    /// `12,5` ou `12.50` → 1250 centimes ; `nil` si illisible, nul, négatif ou à plus de deux décimales.
    public static func centimes(_ saisie: String) -> Int64? {
        let t = saisie.trimmingCharacters(in: .whitespaces).replacingOccurrences(of: ",", with: ".").replacingOccurrences(of: " ", with: "")
        guard t.range(of: #"^\d{1,9}(\.\d{1,2})?$"#, options: .regularExpression) != nil else { return nil }
        let p = t.split(separator: ".", omittingEmptySubsequences: false)
        let entier = Int64(p[0]) ?? 0
        var dec = p.count > 1 ? String(p[1]) : ""
        while dec.count < 2 { dec += "0" }
        let v = entier * 100 + (Int64(dec) ?? 0)
        return v > 0 ? v : nil
    }

    /// `1250` → « 12,50 € ».
    public static func euros(_ centimes: Int64) -> String {
        let a = centimes < 0 ? -centimes : centimes
        return (centimes < 0 ? "-" : "") + "\(a / 100),\(String(format: "%02d", Int(a % 100))) €"
    }

    /// Taux de TVA saisi en pour cent (`20`, `5,5`) → points de base ; `nil` si illisible. Vide : 0.
    public static func tvaBp(_ saisie: String) -> Int? {
        let t = saisie.trimmingCharacters(in: .whitespaces).replacingOccurrences(of: ",", with: ".")
        if t.isEmpty { return 0 }
        guard t.range(of: #"^\d{1,2}(\.\d{1,2})?$"#, options: .regularExpression) != nil else { return nil }
        let p = t.split(separator: ".", omittingEmptySubsequences: false)
        var dec = p.count > 1 ? String(p[1]) : ""
        while dec.count < 2 { dec += "0" }
        let v = (Int(p[0]) ?? 0) * 100 + (Int(dec) ?? 0)
        return v <= 10_000 ? v : nil
    }

    public static func libelleEtat(_ e: String) -> String {
        switch e {
        case "brouillon": return "Brouillon"
        case "soumise": return "En attente de validation"
        case "a_completer": return "À compléter"
        case "validee": return "Validée"
        case "refusee": return "Refusée"
        case "comptabilisee": return "Comptabilisée"
        case "payee": return "Remboursée"
        case "annulee": return "Annulée"
        default: return e
        }
    }

    public static func libelleNature(_ n: String) -> String {
        if let x = natures.first(where: { $0.code == n }) { return x.libelle }
        return n == "kilometrique" ? "Trajet" : n
    }

    public static func jour(_ iso: String) -> String {
        iso.count >= 10 ? "\(iso.dropFirst(8).prefix(2))/\(iso.dropFirst(5).prefix(2))/\(iso.prefix(4))" : iso
    }

    public static func titre(_ n: NoteFrais) -> String { "\(n.numero) · \(n.objet)" }

    public static func detail(_ n: NoteFrais) -> String {
        var s = "\(libelleEtat(n.etat)) · \(euros(n.totalTtcCentimes)) TTC"
        if n.etat == "soumise", n.etapeAttendue == "direction" { s += " · chez la direction" }
        return s
    }

    public static func ligne(_ l: LigneNoteFrais) -> String {
        "\(jour(l.dateDepense)) · \(libelleNature(l.nature)) · \(l.libelle) · \(euros(l.montantTtcCentimes))" + (l.justificatifObjetId != nil ? " · justificatif joint" : " · justificatif manquant")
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
    public static func ordonner(_ l: [NoteFrais]) -> [NoteFrais] {
        l.enumerated().sorted { a, b in
            let (ra, rb) = (rang(a.element.etat), rang(b.element.etat))
            return ra != rb ? ra < rb : a.offset < b.offset
        }.map(\.element)
    }

    public static func soumettable(_ n: NoteFrais) -> Bool { n.etat == "brouillon" || n.etat == "a_completer" }
    public static func annulable(_ n: NoteFrais) -> Bool { ["brouillon", "a_completer", "soumise"].contains(n.etat) }
    public static func decidable(_ n: NoteFrais) -> Bool { n.etat == "soumise" }

    /// Tous les justificatifs sont joints : sinon le serveur refuse la soumission (on le dit avant).
    public static func justificatifsComplets(_ d: NoteFraisDetail) -> Bool {
        d.lignes.allSatisfy { $0.nature == "kilometrique" || $0.justificatifObjetId != nil }
    }

    public static func motifRecevable(_ m: String) -> Bool {
        let t = m.trimmingCharacters(in: .whitespacesAndNewlines)
        return !t.isEmpty && t.count <= maxTexte
    }

    /// Note d'une dépense. `nil` si la saisie est incohérente : le bouton reste alors inactif. Le justificatif (identifiant rendu par le
    /// serveur au dépôt de la photo) est obligatoire ici : une dépense sans ticket ne se soumettrait pas.
    public static func corps(objet: String, date: String, nature: String, libelle: String, montantTtc: String, tva: String, justificatifId: String?, aujourdhui: String) -> CreerNoteFraisBody? {
        let o = objet.trimmingCharacters(in: .whitespacesAndNewlines)
        let l = libelle.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !o.isEmpty, o.count <= maxLibelle, !l.isEmpty, l.count <= maxLibelle,
              let m = centimes(montantTtc), let t = tvaBp(tva), natures.contains(where: { $0.code == nature }),
              date.range(of: #"^\d{4}-\d{2}-\d{2}$"#, options: .regularExpression) != nil, date <= aujourdhui,
              let j = justificatifId, !j.isEmpty else { return nil }
        return CreerNoteFraisBody(objet: o, lignes: [LigneNoteFraisBody(dateDepense: date, nature: nature, libelle: l, montantTtcCentimes: m, tvaBp: t, justificatifObjetId: j)])
    }

    /// Nom de fichier propre à l'envoi (aucun chemin).
    public static func nomJustificatif(horodatage: String, extension ext: String) -> String {
        let e = ext.lowercased().filter { $0.isLetter || $0.isNumber }
        return "ticket-\(horodatage).\(e.isEmpty ? "jpg" : e)"
    }

    public static func envoyable(octets: Int) -> Bool { octets >= 1 && octets <= maxOctets }

    /// Dimensions après réduction : le grand côté ne dépasse pas `coteMaxPhoto` ; jamais d'agrandissement.
    public static func dimensionsReduites(largeur: Int, hauteur: Int) -> (Int, Int) {
        let grand = max(largeur, hauteur)
        if grand <= coteMaxPhoto || largeur <= 0 || hauteur <= 0 { return (largeur, hauteur) }
        let f = Double(coteMaxPhoto) / Double(grand)
        return (max(1, Int((Double(largeur) * f).rounded())), max(1, Int((Double(hauteur) * f).rounded())))
    }

    /// Adresse à ouvrir : le serveur peut rendre un chemin relatif à l'hôte de l'appli.
    public static func adresseAbsolue(base: String, url: String) -> String {
        if url.hasPrefix("http://") || url.hasPrefix("https://") { return url }
        let b = base.hasSuffix("/") ? String(base.dropLast()) : base
        let u = url.hasPrefix("/") ? String(url.dropFirst()) : url
        return b + "/" + u
    }

    public static func questionSoumettre(_ n: NoteFrais) -> String { "Soumettre la note \(n.numero) (\(euros(n.totalTtcCentimes)) TTC) à validation ?" }
    public static func questionAnnuler(_ n: NoteFrais) -> String { "Annuler la note \(n.numero) ?" }
    public static func questionValider(_ n: NoteFrais) -> String { "Valider la note \(n.numero) (\(euros(n.totalTtcCentimes)) TTC) ?" }
    public static func questionRefuser(_ n: NoteFrais) -> String { "Refuser la note \(n.numero) ? L'agent est prévenu avec votre motif." }
    public static func questionRenvoyer(_ n: NoteFrais) -> String { "Renvoyer la note \(n.numero) à l'agent pour la compléter ?" }

    public static let messageCoupure = "La connexion a échoué : le geste n'est peut-être pas enregistré. Actualisez la liste avant de recommencer."
    public static let messagePhotoIllisible = "Cette photo n'a pas pu être lue. Reprenez-la ou choisissez un autre fichier."
    public static let messageTropLourd = "Ce fichier est trop lourd. Reprenez la photo ou choisissez un fichier plus léger."

    public static func intention(_ geste: String, _ id: String, motif: String? = nil) -> String { "ndf-\(geste):\(id):\(motif ?? "")" }
    public static func intentionCreer(_ b: CreerNoteFraisBody) -> String {
        "ndf-creer:\(b.objet):" + b.lignes.map { "\($0.libelle)/\($0.montantTtcCentimes)/\($0.justificatifObjetId ?? "")" }.joined(separator: ",")
    }
    public static func intentionDeposer(_ nom: String, _ taille: Int) -> String { "ndf-justificatif:\(nom):\(taille)" }
}

public extension ApiClient {
    func notesFrais(portee: String) async throws -> [NoteFrais] { try await get("/comptabilite/notes-frais?portee=\(q(portee))") }

    func noteFrais(_ id: String) async throws -> NoteFraisDetail { try await get("/comptabilite/notes-frais/\(seg(id))") }

    func deposerJustificatif(nom: String, octets: Data, cle: String? = nil) async throws -> JustificatifDepose {
        let corps = try Self.encodeur.encode(DeposerJustificatifBody(nom: nom, contenuBase64: octets.base64EncodedString()))
        return try decoder(try await envoyer("POST", "/comptabilite/notes-frais/justificatifs", corps: corps, cle: cle))
    }

    func creerNoteFrais(_ corps: CreerNoteFraisBody, cle: String? = nil) async throws -> NoteFraisDetail {
        try decoder(try await envoyer("POST", "/comptabilite/notes-frais", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func soumettreNoteFrais(_ id: String, cle: String? = nil) async throws -> NoteFraisDetail {
        try decoder(try await envoyer("POST", "/comptabilite/notes-frais/\(seg(id))/soumettre", corps: Data("{}".utf8), cle: cle))
    }

    func validerNoteFrais(_ id: String, cle: String? = nil) async throws -> NoteFraisDetail {
        try decoder(try await envoyer("POST", "/comptabilite/notes-frais/\(seg(id))/valider", corps: Data("{}".utf8), cle: cle))
    }

    private func deciderNote(_ id: String, _ geste: String, _ motif: String, _ cle: String?) async throws -> NoteFraisDetail {
        let m = motif.trimmingCharacters(in: .whitespacesAndNewlines)
        let corps = try Self.encodeur.encode(DecisionNoteFraisBody(motif: m.isEmpty ? nil : m))
        return try decoder(try await envoyer("POST", "/comptabilite/notes-frais/\(seg(id))/\(geste)", corps: corps, cle: cle))
    }

    func refuserNoteFrais(_ id: String, motif: String, cle: String? = nil) async throws -> NoteFraisDetail { try await deciderNote(id, "refuser", motif, cle) }
    func renvoyerNoteFrais(_ id: String, motif: String, cle: String? = nil) async throws -> NoteFraisDetail { try await deciderNote(id, "renvoyer", motif, cle) }
    func annulerNoteFrais(_ id: String, motif: String, cle: String? = nil) async throws -> NoteFraisDetail { try await deciderNote(id, "annuler", motif, cle) }

    func lienJustificatif(note: String, ligne: String) async throws -> LienJustificatif {
        try await get("/comptabilite/notes-frais/\(seg(note))/lignes/\(seg(ligne))/justificatif/lien")
    }
}
