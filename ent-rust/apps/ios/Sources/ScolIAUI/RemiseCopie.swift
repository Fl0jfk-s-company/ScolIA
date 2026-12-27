#if os(iOS)
import ScolIACore
import SwiftUI

let ecranRemiseCopie = EcranDeclare(.remiseCopie) { EcranRemiseCopie(modele: $0.modele) }

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// « Mes rendus » (cahier de textes, socle 20, lot C5), miroir de `RemiseCopie.kt` : les travaux à rendre en ligne, puis
/// pour chacun la réponse à rédiger (brouillon), le dépôt après confirmation avec son accusé, le retour du professeur et
/// la demande de délai. Les fichiers et photos de copie se déposent sur le web.
struct EcranRemiseCopie: View {
    let modele: AppModele

    var body: some View {
        let (du, au) = RemiseCopie.periode(Date())
        List {
            Chargeur(modele: modele, cle: "rendus-\(du)", charger: { direct(try await modele.client!.agendaRemises(du: du, au: au)) }) { agenda, _ in
                let liste = RemiseCopie.aRendre(agenda)
                if liste.isEmpty { Section { Text("Aucun travail à rendre en ligne pour le moment.") } }
                ForEach(liste) { l in
                    NavigationLink {
                        DetailRemise(modele: modele, travailId: l.id)
                    } label: {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(l.titre)
                            Text(RemiseCopie.detail(l)).font(Academie.police(.footnote)).foregroundStyle(.secondary)
                        }
                        .frame(minHeight: 44, alignment: .leading)
                    }
                    .accessibilityIdentifier("rendu-\(l.id)")
                }
            }
        }
        .navigationTitle("Mes rendus")
        .masqueSiCapture()
    }
}

private enum GesteRemise: Identifiable {
    case depot, delai
    var id: Int { self == .depot ? 0 : 1 }
}

private struct DetailRemise: View {
    let modele: AppModele
    let travailId: String
    @State private var version = 0
    @State private var texte: String?
    @State private var commentaire: String?
    @State private var geste: GesteRemise?
    @State private var message = ""
    @State private var tente = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var resultat: String?

    var body: some View {
        List {
            if let r = resultat { Section { Text(r).accessibilityIdentifier("rendu-resultat") } }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Chargeur(modele: modele, cle: "rendu-\(travailId)-\(version)", charger: { direct(try await modele.client!.remise(travailId)) }) { r, _ in
                contenu(r)
            }
        }
        .navigationTitle("Rendre un travail")
        .navigationBarTitleDisplayMode(.inline)
        .masqueSiCapture()
    }

    @ViewBuilder
    private func contenu(_ r: RemiseLue) -> some View {
        let t = Binding(get: { texte ?? RemiseCopie.texteInitial(r) }, set: { texte = $0 })
        let c = Binding(get: { commentaire ?? RemiseCopie.commentaireInitial(r) }, set: { commentaire = $0 })
        Section(r.titre) {
            Text(RemiseCopie.echeance(r))
            Text("\(RemiseCopie.libelleStatut(r.statut)) · \(RemiseCopie.libelleEtat(r.etat))").font(Academie.police(.footnote))
            ForEach(r.depots, id: \.numero) { a in
                Text(RemiseCopie.accuse(a)).font(Academie.police(.footnote)).accessibilityIdentifier("accuse-\(a.numero)")
            }
        }
        if let ret = r.retour {
            Section("Retour du professeur") {
                if let n = RemiseCopie.note(ret) { Text(n).font(Academie.police(.headline)) }
                if !ret.commentaire.isEmpty { Text(ret.commentaire) }
                ForEach(Array(ret.criteres.enumerated()), id: \.offset) { _, k in
                    Text("\(k.libelle) : \(RemiseCopie.libelleNiveau(k.niveau))").font(Academie.police(.footnote))
                }
            }
        }
        if let d = r.demandeDelai { Section { Text(RemiseCopie.libelleDelai(d)) } }
        if r.remiseParGroupe {
            Section { Text("Ce travail se rend en groupe : le dépôt se fait sur le site de l'établissement.").font(Academie.police(.footnote)) }
        } else if r.peutDeposer {
            Section("Votre réponse") {
                TextField("Votre réponse", text: t, axis: .vertical)
                    .lineLimit(4...12)
                    .accessibilityIdentifier("rendu-texte")
                Text(tente ? (RemiseCopie.erreurTexte(t.wrappedValue) ?? "") : "\(t.wrappedValue.trimmingCharacters(in: .whitespacesAndNewlines).count)/\(RemiseCopie.texteMax)")
                    .font(Academie.police(.footnote))
                    .foregroundStyle(tente && RemiseCopie.erreurTexte(t.wrappedValue) != nil ? .red : .secondary)
                TextField("Un mot pour le professeur (facultatif)", text: c, axis: .vertical)
                    .accessibilityIdentifier("rendu-commentaire")
                Text("Les fichiers et photos de copie se déposent sur le site de l'établissement.").font(Academie.police(.footnote))
            }
            Section {
                if RemiseCopie.brouillonPossible(r) {
                    Button("Enregistrer le brouillon") {
                        guard let corps = RemiseCopie.corps(texte: t.wrappedValue, commentaire: c.wrappedValue, pourDepot: false) else { return }
                        Task { await brouillon(corps) }
                    }
                    .disabled(envoi)
                    .accessibilityIdentifier("rendu-brouillon")
                }
                Button("Déposer") {
                    tente = true
                    if RemiseCopie.corps(texte: t.wrappedValue, commentaire: c.wrappedValue, pourDepot: true) != nil { geste = .depot }
                }
                .disabled(envoi)
                .accessibilityIdentifier("rendu-deposer")
            }
        } else {
            Section { Text(r.raisonFermeture ?? "Le dépôt n'est pas ouvert.").accessibilityIdentifier("rendu-ferme") }
        }
        if r.demandeDelai?.etat != "ouverte" {
            Section {
                Button("Demander un délai") { message = ""; geste = .delai }
                    .accessibilityIdentifier("rendu-delai")
            }
        }
        Color.clear.frame(height: 0)
            .sheet(item: $geste) { g in
                FormulaireGeste(geste: g, remise: r, message: $message, envoi: envoi, erreur: erreur) { confirme in
                    guard confirme else { geste = nil; return }
                    Task {
                        if g == .depot {
                            guard let corps = RemiseCopie.corps(texte: t.wrappedValue, commentaire: c.wrappedValue, pourDepot: true) else { return }
                            await deposer(corps)
                        } else {
                            await demander()
                        }
                    }
                }
            }
    }

    @MainActor
    private func executer(_ bloc: () async throws -> Void) async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            try await bloc()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = RemiseCopie.messageCoupure
        } catch {
            erreur = error.localizedDescription
        }
    }

    @MainActor
    private func brouillon(_ corps: CorpsCopie) async {
        let id = travailId
        await executer {
            _ = try await modele.cles.executer(RemiseCopie.intentionBrouillon(id, corps), famille: RemiseCopie.famille(id)) { (k: String) async throws -> RemiseLue in
                try await modele.client!.enregistrerBrouillon(id, corps, cle: k)
            }
            resultat = "Brouillon enregistré. Il n'est pas encore déposé."
        }
    }

    @MainActor
    private func deposer(_ corps: CorpsCopie) async {
        let id = travailId
        await executer {
            let a = try await modele.cles.executer(RemiseCopie.intentionDepot(id, corps), famille: RemiseCopie.famille(id)) { (k: String) async throws -> AccuseCopie in
                try await modele.client!.deposerCopie(id, corps, cle: k)
            }
            resultat = RemiseCopie.accuse(a) + "."
            fin()
        }
    }

    @MainActor
    private func demander() async {
        let id = travailId
        let m = message
        guard RemiseCopie.erreurDelai(m) == nil else { return }
        await executer {
            _ = try await modele.cles.executer(RemiseCopie.intentionDelai(id, m), famille: RemiseCopie.famille(id)) { (k: String) async throws -> DelaiCopie in
                try await modele.client!.demanderDelai(id, message: m, cle: k)
            }
            resultat = "Demande de délai envoyée."
            fin()
        }
    }

    private func fin() {
        geste = nil
        texte = nil
        commentaire = nil
        version += 1
    }
}

private struct FormulaireGeste: View {
    let geste: GesteRemise
    let remise: RemiseLue
    @Binding var message: String
    let envoi: Bool
    let erreur: String?
    let fermer: (Bool) -> Void

    var body: some View {
        NavigationStack {
            Form {
                if geste == .depot {
                    Section { Text(RemiseCopie.confirmationDepot(remise)) }
                } else {
                    Section("Pourquoi ? (facultatif)") {
                        TextField("Un mot pour le professeur", text: $message, axis: .vertical)
                            .lineLimit(2...5)
                            .accessibilityIdentifier("delai-message")
                        if let e = RemiseCopie.erreurDelai(message) { Text(e).font(Academie.police(.footnote)).foregroundStyle(.red) }
                        Text("Le professeur répondra ici.").font(Academie.police(.footnote))
                    }
                }
                if let e = erreur { Section { MessageErreur(texte: e) } }
            }
            .navigationTitle(geste == .depot ? "Déposer ma réponse" : "Demander un délai")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Annuler") { fermer(false) }.disabled(envoi) }
                ToolbarItem(placement: .confirmationAction) {
                    Button(geste == .depot ? "Déposer" : "Envoyer") { fermer(true) }
                        .disabled(envoi)
                        .accessibilityIdentifier("rendu-confirmer")
                }
            }
        }
    }
}
#endif
