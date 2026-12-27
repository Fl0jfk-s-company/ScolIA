#if os(iOS)
import ScolIACore
import SwiftUI

let ecranRevisionsNotes = EcranDeclare(.revisionsNotes) { EcranRevisionsNotes(modele: $0.modele, me: $0.me, espace: $0.espace) }

// « Réviser une note » (socle 21 V7, élève et famille), miroir de `RevisionsNotes.kt` (Android) : envoyer au professeur une
// demande de révision d'une note publiée, lire sa réponse, retirer une demande ouverte. Le serveur juge tout (lien, droit aux
// notes, note publiée, une demande ouverte par évaluation, longueur). Lu à chaque ouverture, jamais gardé hors ligne.

struct EcranRevisionsNotes: View {
    let modele: AppModele
    let me: Me
    let espace: Espace

    var body: some View {
        List {
            switch espace.profil {
            case .eleve:
                if let id = me.eleveId { RevisionsEleve(modele: modele, eleveId: id) } else { Text("Compte élève non lié.") }
            case .famille:
                AvecEnfants(modele: modele) { e in
                    if e.peutVoirNotes { RevisionsEleve(modele: modele, eleveId: e.id) } else { Text("Votre compte n'a pas accès aux notes de cet enfant.") }
                }
            case .personnel:
                Text("Information non disponible.")
            }
        }
        .navigationTitle("Réviser une note")
        .masqueSiCapture()
    }
}

private struct RevisionsLues {
    let revisions: [RevisionNote]
    let demandables: [EvaluationRevisable]
}

private func aujourdHui() -> String {
    let f = DateFormatter()
    f.calendar = Calendar(identifier: .iso8601)
    f.locale = Locale(identifier: "en_US_POSIX")
    f.dateFormat = "yyyy-MM-dd"
    return f.string(from: Date())
}

private struct RevisionsEleve: View {
    let modele: AppModele
    let eleveId: String
    @State private var cible: EvaluationRevisable?
    @State private var retrait: RevisionNote?
    @State private var texte = ""
    @State private var envoi = false
    @State private var message: String?
    @State private var erreur: String?

    var body: some View {
        Chargeur(modele: modele, cle: "revisions-\(eleveId)", charger: {
            let client = modele.client!
            let revisions = RevisionsNotes.trier(try await client.revisionsEleve(eleveId))
            // La période du jour : les notes publiées sans demande ouverte, que le serveur dit révisables.
            let periodes: [PeriodeReleve]
            do { periodes = try await client.periodesReleve() } catch ErreurApi.interdit { periodes = [] }
            var demandables: [EvaluationRevisable] = []
            if let p = FamilleEvaluations.periodeParDefaut(periodes, jour: aujourdHui()) {
                demandables = RevisionsNotes.demandables(try await client.releveExplique(eleveId, periode: p.id), revisions)
            }
            return Lecture(valeur: RevisionsLues(revisions: revisions, demandables: demandables), horsLigne: false, horodatage: Date())
        }) { lues, recharger in
            // Un modificateur posé sur un `Group` de liste s'applique à chaque section : la feuille et la confirmation sont
            // chacune sur leur section, pour n'être présentées qu'une fois.
            Section("Notes que vous pouvez soumettre à révision") {
                if let e = erreur { MessageErreur(texte: e) }
                if let m = message { Text(m) }
                if lues.demandables.isEmpty { Text(RevisionsNotes.aucunePossible) }
                ForEach(lues.demandables) { ev in
                    Button("\(ev.titre) · \(ev.matiere) · \(dateFr(ev.dateEval))") { texte = ""; erreur = nil; message = nil; cible = ev }.disabled(envoi)
                }
            }
            .sheet(item: $cible) { ev in
                    NavigationStack {
                        Form {
                            Section("\(ev.titre) · \(ev.matiere)") {
                                Text("Votre message est envoyé au professeur du cours.").font(Academie.police(.footnote))
                                TextField("Ce qui vous semble à revoir", text: $texte, axis: .vertical).lineLimit(3...8)
                                Text("\(texte.trimmingCharacters(in: .whitespacesAndNewlines).count)/\(RevisionsNotes.messageMax)").font(Academie.police(.caption))
                                if let e = erreur { MessageErreur(texte: e) }
                            }
                        }
                        .navigationTitle("Demander une révision")
                        .interactiveDismissDisabled(envoi)
                        .toolbar {
                            ToolbarItem(placement: .cancellationAction) { Button("Retour") { cible = nil }.disabled(envoi) }
                            ToolbarItem(placement: .confirmationAction) {
                                Button("Envoyer") { Task { await demander(ev, recharger) } }
                                    .disabled(envoi || RevisionsNotes.message(texte) == nil)
                            }
                        }
                    }
                }
            Section("Vos demandes") {
                if lues.revisions.isEmpty { Text(RevisionsNotes.aucune) }
                ForEach(lues.revisions) { r in
                    VStack(alignment: .leading, spacing: 4) {
                        Ligne(titre: r.evaluationTitre, detail: "\(r.matiereLibelle) · \(RevisionsNotes.libelleEtat(r.etat))")
                        Text(r.message).font(Academie.police(.callout))
                        if let rep = r.reponse, !rep.isEmpty { Text("Réponse : \(rep)").font(Academie.police(.callout)) }
                        if RevisionsNotes.retirable(r) {
                            Button("Retirer la demande", role: .destructive) { retrait = r }.buttonStyle(.borderless).disabled(envoi)
                        }
                    }
                }
            }
            .confirmationDialog("Retirer la demande ?", isPresented: Binding(get: { retrait != nil }, set: { if !$0 { retrait = nil } }), titleVisibility: .visible) {
                    Button("Retirer", role: .destructive) { if let r = retrait { Task { await retirer(r, recharger) } } }
                } message: {
                    if let r = retrait { Text("\(r.evaluationTitre) : le professeur ne verra plus cette demande.") }
                }
        }
    }

    @MainActor
    private func demander(_ ev: EvaluationRevisable, _ recharger: () -> Void) async {
        guard let m = RevisionsNotes.message(texte) else { return }
        let corps = RevisionSaisie(eleveId: eleveId, evaluationId: ev.evaluationId, message: m)
        await agir(RevisionsNotes.demandee, recharger) {
            _ = try await modele.cles.executer(RevisionsNotes.intentionDemander(corps), famille: RevisionsNotes.familleDemander(corps)) { (k: String) async throws -> RevisionNote in
                try await modele.client!.demanderRevision(corps, cle: k)
            }
        }
    }

    @MainActor
    private func retirer(_ r: RevisionNote, _ recharger: () -> Void) async {
        await agir(RevisionsNotes.retiree, recharger) {
            try await modele.cles.executer(RevisionsNotes.intention("retirer", r.id)) { (k: String) async throws -> Void in
                try await modele.client!.retirerRevision(r.id, cle: k)
            }
        }
    }

    @MainActor
    private func agir(_ succes: String, _ recharger: () -> Void, _ action: () async throws -> Void) async {
        envoi = true
        erreur = nil
        message = nil
        // Après un échec, la demande reste ouverte avec son texte : rien n'est à réécrire.
        defer { envoi = false; retrait = nil }
        do {
            try await action()
            message = succes
            texte = ""
            cible = nil
            recharger()
        } catch ErreurApi.nonAuthentifie {
            cible = nil
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            cible = nil
            modele.miseAJourRequise = m
        } catch {
            erreur = error.localizedDescription
        }
    }
}
#endif
