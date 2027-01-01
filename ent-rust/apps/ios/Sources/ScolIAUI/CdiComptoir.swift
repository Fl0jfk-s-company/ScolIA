#if os(iOS)
import AVFoundation
import ScolIACore
import SwiftUI

let ecranCdiComptoir = EcranDeclare(.cdiComptoir) { EcranCdiComptoir(modele: $0.modele) }

/// Comptoir du CDI (socle 45, lot BIB9), miroir de `CdiComptoir.kt` : scanner la carte de l'emprunteur puis les exemplaires
/// pour prêter, scanner un exemplaire pour enregistrer son retour, prolonger un prêt, lire l'état d'un exemplaire. Le serveur
/// décide de tout ; la dérogation (retard, maximum atteint) exige un motif et une confirmation. Le jeton de la carte reste en
/// mémoire le temps du passage (jamais sauvegardé, jamais affiché). Catalogage, cartes et séries de classe : web.
struct EcranCdiComptoir: View {
    let modele: AppModele
    @State private var mode = "pret"
    // Secret de la carte : en mémoire seulement, jamais affiché.
    @State private var jeton: String?
    @State private var emprunteur: EmprunteurCdi?
    @State private var prets: [PretComptoirCdi] = []
    @State private var saisie = ""
    @State private var info: String?
    @State private var erreur: String?
    @State private var exemplaire: ExemplaireCdi?
    @State private var notices: [NoticeCdi] = []
    @State private var occupe = false
    @State private var scanner = false
    @State private var derogation: OuvrirPretCdiBody?
    @State private var raison = ""
    // Carte lue pendant une coupure : les prêts sont gardés jusqu'au retour du réseau.
    @State private var horsLigne = false
    @State private var file = EtatFileComptoir()

    private static let formats: [AVMetadataObject.ObjectType] = [.code128, .code39, .ean13, .qr]

    var body: some View {
        List {
            Section {
                Picker("Mode", selection: $mode) {
                    Text("Prêt").tag("pret")
                    Text("Retour").tag("retour")
                    Text("Vérifier").tag("verifier")
                }
                .pickerStyle(.segmented)
                .accessibilityIdentifier("cdi-mode")
                Text(consigne).font(Academie.police(.footnote))
                if let info { Text(info).accessibilityIdentifier("cdi-info") }
                if let erreur { Text(erreur).foregroundStyle(.red).accessibilityIdentifier("cdi-erreur") }
                Button("Scanner") { scanner = true }
                    .disabled(occupe)
                    .frame(minHeight: 44)
                    .accessibilityIdentifier("cdi-scanner")
                TextField("Ou saisissez le code-barres de l'exemplaire", text: $saisie)
                    .textInputAutocapitalization(.never)
                    .autocorrectionDisabled()
                    .accessibilityIdentifier("cdi-saisie")
                Button("Valider le code") {
                    let c = saisie
                    saisie = ""
                    traiter(c)
                }
                .disabled(occupe || saisie.trimmingCharacters(in: .whitespaces).isEmpty)
                .frame(minHeight: 44)
                .accessibilityIdentifier("cdi-valider-saisie")
            }
            if !file.attente.isEmpty {
                Section("\(file.attente.count) opération(s) en attente d'envoi") {
                    ForEach(file.attente, id: \.cle) { Text(FileComptoir.libelle($0)) }
                    Button("Envoyer maintenant") { envoyerFile() }
                        .disabled(occupe)
                        .frame(minHeight: 44)
                        .accessibilityIdentifier("cdi-envoyer")
                }
            }
            if !file.conflits.isEmpty {
                Section("Refusés à l'envoi : à régler au comptoir") {
                    ForEach(Array(file.conflits.enumerated()), id: \.offset) { Text(FileComptoir.libelleConflit($0.element)) }
                    Button("C'est réglé") { modele.fileComptoir.oublierConflits(); file = modele.fileComptoir.etat() }
                        .frame(minHeight: 44)
                        .accessibilityIdentifier("cdi-conflits-vus")
                }
            }
            if emprunteur == nil && horsLigne {
                Button("Terminer ce passage") { terminer() }.frame(minHeight: 44)
            }
            if let e = emprunteur {
                Section("Emprunteur") {
                    VStack(alignment: .leading, spacing: 4) {
                        Text(ComptoirCdi.nomComplet(e)).font(Academie.police(.headline))
                        Text(ComptoirCdi.libelleCategorie(e.categorie))
                        Text(ComptoirCdi.libelleComptes(e))
                    }
                    .accessibilityElement(children: .combine)
                    .accessibilityIdentifier("cdi-emprunteur")
                    if prets.isEmpty { Text("Aucun prêt en cours.") }
                    ForEach(prets) { p in
                        VStack(alignment: .leading) {
                            Ligne(titre: ComptoirCdi.libellePret(p), detail: ComptoirCdi.libelleEcheance(p))
                            Button("Prolonger") { prolonger(p) }
                                .disabled(occupe)
                                .frame(minHeight: 44)
                                .accessibilityIdentifier("cdi-prolonger-\(p.id)")
                        }
                    }
                    Button("Terminer ce passage") { terminer() }
                        .frame(minHeight: 44)
                        .accessibilityIdentifier("cdi-terminer")
                }
            }
            if let x = exemplaire {
                Section("Exemplaire") {
                    Ligne(titre: ComptoirCdi.libelleExemplaire(x),
                          detail: [x.codeBarres, x.cote ?? "", x.localisation].filter { !$0.isEmpty }.joined(separator: " · "),
                          droite: ComptoirCdi.libelleStatut(x.statut))
                }
            }
            if !notices.isEmpty {
                Section("Notices") {
                    ForEach(notices) { n in
                        Ligne(titre: n.titre,
                              detail: n.auteurs.map { a in [a.prenom, a.nom].compactMap { $0 }.joined(separator: " ") }.joined(separator: ", "),
                              droite: n.exemplaires == 0 ? "Aucun exemplaire" : "\(n.disponibles)/\(n.exemplaires) disponibles")
                    }
                }
            }
            Text("Le catalogage, les cartes et les séries de classe se font sur le web.").font(Academie.police(.footnote))
        }
        .navigationTitle("Comptoir du CDI")
        .task {
            file = modele.fileComptoir.etat()
            if !file.attente.isEmpty { envoyerFile() }
        }
        .sheet(isPresented: $scanner) {
            ScannerQR(consigne: emprunteur == nil && mode == "pret" ? "Caméra : visez la carte de l'emprunteur" : "Caméra : visez le code-barres de l'exemplaire",
                      formats: Self.formats) { code in
                scanner = false
                traiter(code)
            }
            .ignoresSafeArea()
        }
        .sheet(isPresented: Binding(get: { derogation != nil }, set: { if !$0 { derogation = nil; raison = "" } })) {
            NavigationStack {
                Form {
                    Section {
                        Text("Le serveur a refusé ce prêt (retard ou maximum atteint). Une dérogation est consignée avec son motif.")
                        TextField("Motif (3 à 300 caractères)", text: $raison)
                            .accessibilityIdentifier("cdi-motif")
                    }
                }
                .navigationTitle("Prêter malgré tout ?")
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) { Button("Annuler") { derogation = nil; raison = "" } }
                    ToolbarItem(placement: .confirmationAction) {
                        Button("Prêter avec dérogation") {
                            if let d = derogation, let m = ComptoirCdi.motifDerogation(raison) { preter(d.codeBarres, motif: m) }
                        }
                        .disabled(occupe || ComptoirCdi.motifDerogation(raison) == nil)
                        .accessibilityIdentifier("cdi-deroger")
                    }
                }
            }
        }
    }

    private var consigne: String {
        switch mode {
        case "retour": return "Scannez chaque exemplaire rendu : le retour est enregistré aussitôt."
        case "verifier": return "Scannez un exemplaire pour lire son état, ou l'ISBN d'un livre pour trouver sa notice."
        default: return "Scannez la carte de l'emprunteur, puis les exemplaires à lui prêter."
        }
    }

    private func agir(_ travail: @escaping @MainActor () async throws -> Void) {
        occupe = true
        info = nil
        erreur = nil
        notices = []
        Task { @MainActor in
            defer { occupe = false }
            do {
                try await travail()
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch is CancellationError {
                return
            } catch ErreurApi.introuvable {
                erreur = "Introuvable : carte non reconnue ou exemplaire inconnu dans cet établissement."
            } catch {
                erreur = error.localizedDescription
            }
        }
    }

    private func terminer() {
        jeton = nil
        emprunteur = nil
        prets = []
        derogation = nil
        raison = ""
        horsLigne = false
    }

    private func garder(_ genre: String, _ code: String, _ j: String?, _ cle: String) {
        let op = OperationComptoir(cle: cle, genre: genre, code: code, jeton: j)
        if modele.fileComptoir.ajouter(op) {
            info = "Pas de réseau : \(FileComptoir.libelle(op).lowercased()) gardé sur l'appareil, envoi au retour du réseau."
        } else {
            erreur = "Trop d'opérations en attente : retrouvez le réseau avant de continuer."
        }
        file = modele.fileComptoir.etat()
    }

    private func envoyerFile() {
        agir {
            file = try await modele.fileComptoir.synchroniser { try await modele.client!.envoyerOperationComptoir($0) }
            if file.attente.isEmpty { info = "Tout est envoyé." }
        }
    }

    private func rafraichir(_ j: String) async throws {
        let c = modele.client!
        emprunteur = try await c.emprunteurCdi(j)
        prets = ComptoirCdi.pretsTries(try await c.pretsEnCoursCdi(j))
    }

    private func identifier(_ j: String) {
        agir {
            terminer()
            mode = "pret"
            exemplaire = nil
            do {
                try await rafraichir(j)
            } catch ErreurApi.horsLigne {
                horsLigne = true
                info = "Carte lue sans réseau : les prêts seront vérifiés à l'envoi."
            }
            jeton = j
        }
    }

    private func preter(_ code: String, motif: String? = nil) {
        guard let j = jeton, emprunteur != nil || horsLigne else {
            erreur = "Scannez d'abord la carte de l'emprunteur."
            return
        }
        guard let e = emprunteur else {
            info = nil
            erreur = nil
            garder("pret", code, j, UUID().uuidString.lowercased())
            return
        }
        let corps = OuvrirPretCdiBody(jeton: j, codeBarres: code, derogationMotif: motif)
        agir {
            do {
                let p = try await modele.cles.executer(ComptoirCdi.intentionPret(e.personneId, code)) { k in try await modele.client!.ouvrirPretCdi(corps, cle: k) }
                info = "Prêt enregistré : \(ComptoirCdi.libellePret(p)), \(ComptoirCdi.libelleEcheance(p))."
                derogation = nil
                raison = ""
                try await rafraichir(j)
            } catch {
                if motif == nil && ComptoirCdi.derogationPossible(error) {
                    erreur = error.localizedDescription
                    derogation = corps
                } else if motif == nil, case ErreurApi.horsLigne = error {
                    let intention = ComptoirCdi.intentionPret(e.personneId, code)
                    garder("pret", code, j, modele.cles.cle(intention))
                    modele.cles.oublier(intention)
                } else {
                    throw error
                }
            }
        }
    }

    private func rendre(_ code: String) {
        agir {
            let intention = ComptoirCdi.intentionRetour(code)
            do {
                let r = try await modele.cles.executer(intention) { k in try await modele.client!.retourCdi(code, cle: k) }
                info = ComptoirCdi.libelleRetour(r)
                if let j = jeton { try await rafraichir(j) }
            } catch ErreurApi.horsLigne {
                garder("retour", code, nil, modele.cles.cle(intention))
                modele.cles.oublier(intention)
            }
        }
    }

    private func verifier(_ code: String) {
        agir {
            exemplaire = nil
            exemplaire = try await modele.client!.exemplaireParCodeCdi(code)
        }
    }

    private func chercherIsbn(_ isbn: String) {
        agir {
            exemplaire = nil
            notices = try await modele.client!.chercherNoticesCdi(isbn)
            if notices.isEmpty { info = "Aucune notice pour l'ISBN \(isbn)." }
        }
    }

    private func prolonger(_ p: PretComptoirCdi) {
        agir {
            do {
                let n = try await modele.cles.executer(ComptoirCdi.intentionProlongation(p.id)) { k in try await modele.client!.prolongerPretComptoirCdi(p.id, cle: k) }
                info = "Prêt prolongé : \(ComptoirCdi.libelleEcheance(n))."
                if let j = jeton { try await rafraichir(j) }
            } catch ErreurApi.refus(_, let m) {
                erreur = m
            } catch ErreurApi.codee(_, let c) {
                erreur = c.message.isEmpty ? "Prolongation refusée." : c.message
            }
        }
    }

    private func traiter(_ lu: String) {
        // En vérification, un EAN de livre (ISBN) cherche la notice plutôt qu'un exemplaire.
        if mode == "verifier", let isbn = ComptoirCdi.isbn13(lu) {
            chercherIsbn(isbn)
            return
        }
        switch ComptoirCdi.classer(lu) {
        case nil: erreur = "Code illisible : recommencez ou saisissez-le à la main."
        case .carte(let j)?: identifier(j)
        case .exemplaire(let c)?:
            switch mode {
            case "retour": rendre(c)
            case "verifier": verifier(c)
            default: preter(c)
            }
        }
    }
}
#endif
