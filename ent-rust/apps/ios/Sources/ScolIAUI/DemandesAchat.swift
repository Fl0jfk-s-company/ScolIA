#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

let ecranDemandesAchat = EcranDeclare(.demandesAchat) { EcranDemandesAchat(modele: $0.modele) }

/// Un geste en attente de confirmation : son code serveur, la question posée, et si un motif est exigé.
private struct GesteAchat: Identifiable {
    let code: String
    let libelle: String
    let question: String
    let motifObligatoire: Bool
    var id: String { code }
}

private enum VueAchat: String, CaseIterable, Identifiable {
    case mes = "Mes demandes"
    case aValider = "À valider"
    case nouvelle = "Nouvelle"
    var id: String { rawValue }
}

/// Comptabilité, demandes d'achat (socle 48, CG3), miroir de `DemandesAchat.kt` : créer une demande courte et la soumettre,
/// suivre ses états ; pour un responsable, la liste « À valider » avec les contrôles et valider, refuser ou renvoyer.
/// Rien n'est mis en cache hors ligne ; chaque geste passe par une confirmation, et le serveur juge les droits.
struct EcranDemandesAchat: View {
    let modele: AppModele
    @State private var vue: VueAchat = .mes
    @State private var choisie: DemandeAchat?
    @State private var version = 0
    @State private var info: String?

    var body: some View {
        Group {
            if let d = choisie {
                DetailAchat(modele: modele, demande: d, aValider: vue == .aValider, onRetour: { choisie = nil; version += 1 }, onInfo: { info = $0 })
            } else {
                List {
                    if let i = info { Section { Text(i).accessibilityAddTraits(.updatesFrequently) } }
                    Section {
                        Picker("Vue", selection: $vue) { ForEach(VueAchat.allCases) { Text($0.rawValue).tag($0) } }
                            .pickerStyle(.segmented)
                            .onChange(of: vue) { _, _ in info = nil }
                    }
                    if vue == .nouvelle {
                        NouvelleDemandeAchat(modele: modele) { d in
                            info = "Demande \(d.numero) enregistrée en brouillon."
                            version += 1
                            vue = .mes
                            choisie = d
                        }
                    } else {
                        let portee = vue == .mes ? "mes" : "a_valider"
                        Chargeur(modele: modele, cle: "achats#\(portee)#\(version)", charger: { direct(DemandesAchat.ordonner(try await modele.client!.demandesAchat(portee: portee))) }) { l, recharger in
                            if l.isEmpty { Text(vue == .mes ? "Aucune demande." : "Aucune demande à valider.").font(Academie.police(.subheadline)) }
                            ForEach(l) { x in
                                Button { info = nil; choisie = x } label: { Ligne(titre: DemandesAchat.titre(x), detail: DemandesAchat.detail(x)) }
                                    .buttonStyle(.plain)
                            }
                            Button("Actualiser") { recharger() }
                        }
                    }
                }
            }
        }
        .navigationTitle("Demandes d'achat")
        .masqueSiCapture()
    }
}

private struct NouvelleDemandeAchat: View {
    let modele: AppModele
    let onCreee: (DemandeAchat) -> Void
    @State private var objet = ""
    @State private var designation = ""
    @State private var quantite = "1"
    @State private var prix = ""
    @State private var fournisseur = ""
    @State private var lieu = ""
    @State private var justification = ""
    @State private var erreur: String?
    @State private var envoi = false
    @State private var confirmer = false
    @State private var categorie: String?

    private var corps: CreerDemandeAchatBody? {
        DemandesAchat.corps(objet: objet, designation: designation, quantite: quantite, prixHt: prix, fournisseur: fournisseur, lieu: lieu, justification: justification, categorie: categorie)
    }

    var body: some View {
        Section("Nouvelle demande") {
            TextField("Objet de la demande", text: $objet)
            TextField("Article", text: $designation)
            TextField("Quantité", text: $quantite).keyboardType(.numberPad)
            TextField("Prix HT unitaire (€)", text: $prix).keyboardType(.decimalPad)
            Chargeur(modele: modele, cle: "achats-categories", charger: { direct(DemandesAchat.categoriesChoisissables(try await modele.client!.categoriesAchat())) }) { cats, _ in
                Text("Catégorie d'achat").font(Academie.police(.headline))
                if cats.isEmpty { Text("Aucune catégorie d'achat n'est configurée : demandez à la comptabilité.").font(Academie.police(.footnote)) }
                ForEach(cats) { c in
                    Button { categorie = c.code } label: { Ligne(titre: (categorie == c.code ? "● " : "○ ") + c.libelle, detail: c.code) }.buttonStyle(.plain)
                }
            }
            TextField("Fournisseur suggéré (facultatif)", text: $fournisseur)
            TextField("Lieu de livraison (facultatif)", text: $lieu)
            TextField("Justification (facultatif)", text: $justification, axis: .vertical).lineLimit(2...6)
            Text("Une demande plus détaillée (plusieurs articles, devis, pièces) se complète sur le web.").font(Academie.police(.footnote))
            if let e = erreur { MessageErreur(texte: e) }
            Button("Créer la demande") { erreur = nil; confirmer = true }.disabled(corps == nil || envoi)
        }
        .confirmationDialog("Enregistrer cette demande en brouillon ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Enregistrer") { if let b = corps { Task { await creer(b) } } }
            Button("Annuler", role: .cancel) {}
        } message: {
            if let b = corps, let l = b.lignes.first {
                Text("\(b.objet) · \(l.quantite) × \(DemandesAchat.euros(l.puHtCentimes)) HT. Vous la soumettrez ensuite à validation.")
            }
        }
    }

    @MainActor
    private func creer(_ b: CreerDemandeAchatBody) async {
        envoi = true
        defer { envoi = false }
        do {
            let d: DemandeAchatDetail = try await modele.cles.executer(DemandesAchat.intentionCreer(b)) { (k: String) in try await modele.client!.creerDemandeAchat(b, cle: k) }
            onCreee(d.demande)
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = DemandesAchat.messageCoupure
        } catch {
            erreur = error.localizedDescription
        }
    }
}

/// Ajouter un article à un brouillon, le sien ou la demande partagée d'un collègue : le serveur juge qui le peut.
private struct AjouterArticleAchat: View {
    let modele: AppModele
    let demande: String
    let onAjoute: () -> Void
    @State private var ouvert = false
    @State private var designation = ""
    @State private var quantite = "1"
    @State private var prix = ""
    @State private var categorie: String?
    @State private var erreur: String?
    @State private var envoi = false

    private var corps: AjouterLigneAchatBody? {
        DemandesAchat.ligne(designation: designation, quantite: quantite, prixHt: prix, categorie: categorie)
    }

    var body: some View {
        if !ouvert {
            Button("Ajouter un article") { ouvert = true }
        } else {
            TextField("Article", text: $designation)
            TextField("Quantité", text: $quantite).keyboardType(.numberPad)
            TextField("Prix HT unitaire (€)", text: $prix).keyboardType(.decimalPad)
            Chargeur(modele: modele, cle: "achats-categories-ligne", charger: { direct(DemandesAchat.categoriesChoisissables(try await modele.client!.categoriesAchat())) }) { cats, _ in
                ForEach(cats) { c in
                    Button { categorie = c.code } label: { Ligne(titre: (categorie == c.code ? "● " : "○ ") + c.libelle, detail: c.code) }.buttonStyle(.plain)
                }
            }
            if let e = erreur { MessageErreur(texte: e) }
            Button("Ajouter") { if let b = corps { Task { await ajouter(b) } } }.disabled(corps == nil || envoi)
        }
    }

    @MainActor
    private func ajouter(_ b: AjouterLigneAchatBody) async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            let intention = DemandesAchat.intention("ligne", demande, motif: "\(b.ligne.designation)/\(b.ligne.quantite)/\(b.ligne.puHtCentimes)")
            let _: Bool = try await modele.cles.executer(intention) { (k: String) in
                try await modele.client!.ajouterLigneAchat(demande, b, cle: k)
                return true
            }
            ouvert = false
            onAjoute()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = DemandesAchat.messageCoupure
        } catch {
            erreur = error.localizedDescription
        }
    }
}

private struct DetailAchat: View {
    let modele: AppModele
    let demande: DemandeAchat
    let aValider: Bool
    let onRetour: () -> Void
    let onInfo: (String) -> Void
    @State private var version = 0
    @State private var geste: GesteAchat?
    @State private var motif = ""
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        List {
            Section { Button("‹ Retour à la liste") { onRetour() } }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Chargeur(modele: modele, cle: "achat-detail#\(demande.id)#\(version)", charger: { direct(try await modele.client!.demandeAchat(demande.id)) }) { det, recharger in
                let x = det.demande
                Ligne(titre: DemandesAchat.titre(x), detail: DemandesAchat.detail(x))
                if let m = x.motifDecision { Text("Motif : \(m)").font(Academie.police(.subheadline)) }
                if let f = x.fournisseurSuggere { Text("Fournisseur suggéré : \(f)").font(Academie.police(.subheadline)) }
                if let l = x.lieuLivraison { Text("Livraison : \(l)").font(Academie.police(.subheadline)) }
                if let j = x.justification { Text("Justification : \(j)").font(Academie.police(.subheadline)) }
                Text("Lignes").font(Academie.police(.headline)).accessibilityAddTraits(.isHeader)
                ForEach(Array(det.lignes.enumerated()), id: \.offset) { _, l in
                    Ligne(titre: l.designation, detail: "\(l.quantite) × \(DemandesAchat.euros(l.puHtCentimes)) HT", droite: DemandesAchat.euros(l.totalHtCentimes))
                }
                if !aValider && DemandesAchat.soumettable(x) {
                    AjouterArticleAchat(modele: modele, demande: x.id) { version += 1 }
                }
                let alertes = DemandesAchat.alertes(det.controles)
                if !alertes.isEmpty {
                    Text("Contrôles").font(Academie.police(.headline)).accessibilityAddTraits(.isHeader)
                    ForEach(alertes, id: \.self) { Text($0).foregroundStyle(.red).font(Academie.police(.subheadline)) }
                }
                ForEach(det.controles.disponibles.filter { $0.budgete }, id: \.compteNumero) {
                    Ligne(titre: "Compte \($0.compteNumero)", detail: $0.compteLibelle, droite: DemandesAchat.euros($0.disponibleApresCentimes))
                }
                if !det.validations.isEmpty {
                    Text("Historique").font(Academie.police(.headline)).accessibilityAddTraits(.isHeader)
                    ForEach(Array(det.validations.enumerated()), id: \.offset) { _, v in
                        let e = DemandesAchat.libelleEtape(v.etape)
                        Ligne(titre: (e.isEmpty ? v.etape : e) + " · " + v.decision, detail: v.motif)
                    }
                }
                if !aValider && DemandesAchat.soumettable(x) {
                    Button("Soumettre") { demander(GesteAchat(code: "soumettre", libelle: "Soumettre", question: DemandesAchat.questionSoumettre(x), motifObligatoire: false)) }
                }
                if aValider && DemandesAchat.decidable(x) {
                    Button("Valider") { demander(GesteAchat(code: "valider", libelle: "Valider", question: DemandesAchat.questionValider(x), motifObligatoire: DemandesAchat.motifObligatoireValider(x, det.controles))) }
                    Button("Renvoyer") { demander(GesteAchat(code: "renvoyer", libelle: "Renvoyer", question: DemandesAchat.questionRenvoyer(x), motifObligatoire: true)) }
                    Button("Refuser", role: .destructive) { demander(GesteAchat(code: "refuser", libelle: "Refuser", question: DemandesAchat.questionRefuser(x), motifObligatoire: true)) }
                }
                if !aValider && DemandesAchat.annulable(x) {
                    Button("Annuler la demande", role: .destructive) { demander(GesteAchat(code: "annuler", libelle: "Annuler la demande", question: DemandesAchat.questionAnnuler(x), motifObligatoire: true)) }
                }
                Button("Actualiser") { recharger() }
            }
        }
        .sheet(item: $geste) { g in feuille(g) }
    }

    private func demander(_ g: GesteAchat) {
        motif = ""
        erreur = nil
        geste = g
    }

    private func feuille(_ g: GesteAchat) -> some View {
        NavigationStack {
            Form {
                Section { Text(g.question) }
                if g.motifObligatoire || g.code == "valider" {
                    Section(g.motifObligatoire ? "Motif (obligatoire)" : "Motif (facultatif)") {
                        TextField("Motif", text: $motif, axis: .vertical).lineLimit(2...6)
                    }
                }
                Section {
                    Button(g.libelle) { Task { await executer(g) } }
                        .disabled(envoi || (g.motifObligatoire && !DemandesAchat.motifRecevable(motif)))
                    Button("Annuler", role: .cancel) { geste = nil }.disabled(envoi)
                }
            }
            .navigationTitle("Confirmer")
            .navigationBarTitleDisplayMode(.inline)
        }
        .masqueSiCapture()
    }

    @MainActor
    private func executer(_ g: GesteAchat) async {
        envoi = true
        erreur = nil
        defer { envoi = false; geste = nil }
        let m = motif
        do {
            let _: DemandeAchatDetail = try await modele.cles.executer(DemandesAchat.intention(g.code, demande.id, motif: m)) { (k: String) in
                let c = modele.client!
                switch g.code {
                case "soumettre": return try await c.soumettreDemandeAchat(demande.id, cle: k)
                case "valider": return try await c.validerDemandeAchat(demande.id, motif: m, cle: k)
                case "refuser": return try await c.refuserDemandeAchat(demande.id, motif: m, cle: k)
                case "renvoyer": return try await c.renvoyerDemandeAchat(demande.id, motif: m, cle: k)
                default: return try await c.annulerDemandeAchat(demande.id, motif: m, cle: k)
                }
            }
            onInfo("Demande \(demande.numero) : \(g.libelle.lowercased()) enregistré.")
            version += 1
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let mm) {
            modele.miseAJourRequise = mm
        } catch ErreurApi.horsLigne {
            erreur = DemandesAchat.messageCoupure
            version += 1
        } catch ErreurApi.interdit {
            erreur = DemandesAchat.sansDroit
            version += 1
        } catch {
            erreur = error.localizedDescription
            version += 1
        }
    }
}
#endif
