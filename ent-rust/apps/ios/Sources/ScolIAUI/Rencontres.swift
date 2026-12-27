#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

let ecranRencontres = EcranDeclare(.rencontres) { EcranRencontres(modele: $0.modele) }

/// Rencontres parents-professeurs (socle 8, S28), miroir de `Rencontres.kt` : la famille choisit une rencontre ouverte pour
/// son enfant, puis réserve ou annule un créneau avec chaque enseignant. Le serveur juge tout. Aucune lecture ni écriture
/// ne passe par le cache hors ligne (disponibilités changeantes).
struct EcranRencontres: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "rencontres", charger: {
                direct(try await modele.client!.rencontresFamille())
            }) { liste, _ in
                if liste.isEmpty { Text("Aucune rencontre ouverte pour le moment.") }
                ForEach(liste) { r in
                    NavigationLink {
                        CreneauxRencontre(modele: modele, r: r)
                    } label: {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(r.titre).font(Academie.police(.headline))
                            Text("Pour \(r.elevePrenom)" + (r.classeLibelle.isEmpty ? "" : " · \(r.classeLibelle)")).font(Academie.police(.subheadline)).foregroundStyle(.secondary)
                        }
                        .accessibilityElement(children: .combine)
                    }
                }
            }
        }
        .navigationTitle("Rencontres parents-professeurs")
        .masqueSiCapture()
    }
}

private struct CreneauxRencontre: View {
    private enum Action: Identifiable {
        case reserver(EnseignantCreneaux, CreneauVu)
        case annuler(EnseignantCreneaux, CreneauVu)
        var id: String {
            switch self {
            case .reserver(_, let c): return "r-\(c.id)"
            case .annuler(_, let c): return "a-\(c.id)"
            }
        }
    }

    let modele: AppModele
    let r: RencontreFamille
    @State private var version = 0
    @State private var action: Action?
    @State private var envoi = false
    @State private var erreur: String?
    @State private var resultat: String?
    @State private var entree: EntreeSalle?
    @State private var attente: String?
    /// Salle d'attente : le rendez-vous attendu ; on redemande à entrer à intervalle régulier tant que l'écran est ouvert.
    @State private var attenteDe: String?

    var body: some View {
        List {
            if let m = attente { Section { Text(m).accessibilityIdentifier("visio-attente") } }
            if let m = resultat {
                Section { Text(m).font(Academie.police(.headline)).accessibilityAddTraits(.updatesFrequently) }
            }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Chargeur(modele: modele, cle: "rencontre-\(r.rencontreId)-\(r.eleveId)#\(version)", charger: {
                direct(try await modele.client!.creneauxRencontre(r.rencontreId, eleveId: r.eleveId))
            }) { enseignants, _ in
                let miens = Rencontres.mesRendezVous(enseignants)
                if !miens.isEmpty {
                    Section("Vos rendez-vous") {
                        ForEach(miens) { m in Text(Rencontres.libelleRendezVous(m.enseignant, m.creneau)) }
                    }
                }
                if enseignants.isEmpty { Text("Aucun enseignant n'a encore proposé de créneau.") }
                ForEach(enseignants) { e in
                    Section {
                        let creneaux = Rencontres.visibles(e)
                        if creneaux.isEmpty { Text("Aucun créneau disponible.") }
                        ForEach(creneaux) { c in
                            HStack {
                                VStack(alignment: .leading) {
                                    Text(Rencontres.libelleCreneau(c))
                                    Text(Rencontres.libelleEtat(c.etat)).font(Academie.police(.subheadline)).foregroundStyle(.secondary)
                                }
                                Spacer()
                                if Rencontres.reserverPossible(c) {
                                    Button("Réserver") { action = .reserver(e, c) }.buttonStyle(.bordered).disabled(envoi)
                                } else if Rencontres.annulerPossible(c) {
                                    HStack {
                                        if VisioRdv.rejoignable(c, maintenant: Date()) {
                                            Button("Rejoindre") { Task { await rejoindre(c) } }.buttonStyle(.borderedProminent).disabled(envoi)
                                                .accessibilityIdentifier("rejoindre-\(c.id)")
                                        }
                                        Button("Annuler", role: .destructive) { action = .annuler(e, c) }.buttonStyle(.bordered).disabled(envoi)
                                    }
                                }
                            }
                        }
                    } header: {
                        VStack(alignment: .leading) {
                            Text(e.nom)
                            if !e.matieres.isEmpty { Text(e.matieres).font(Academie.police(.footnote)) }
                        }
                    }
                }
            }
        }
        .navigationTitle(r.titre)
        .navigationBarTitleDisplayMode(.inline)
        .masqueSiCapture()
        .task(id: attenteDe) {
            guard let id = attenteDe else { return }
            // Une nouvelle réponse « attente » garde le même identifiant : c'est la boucle qui relance, pas la clé de la tâche.
            while !Task.isCancelled && attenteDe == id {
                try? await Task.sleep(nanoseconds: VisioRdv.relanceAttenteNanosecondes)
                if Task.isCancelled { return }
                await essai(id)
            }
        }
        .fullScreenCover(item: $entree) { e in
            SalleVisioHote(url: e.url, jeton: e.jeton) { entree = nil }
        }
        .confirmationDialog(titreConfirmation, isPresented: Binding(get: { action != nil }, set: { if !$0 { action = nil } }), titleVisibility: .visible, presenting: action) { a in
            switch a {
            case .reserver(_, let c):
                Button("Réserver") { Task { await executer(reserver: true, creneau: c) } }
            case .annuler(_, let c):
                Button("Annuler le rendez-vous", role: .destructive) { Task { await executer(reserver: false, creneau: c) } }
            }
            Button("Garder", role: .cancel) {}
        } message: { a in
            switch a {
            case .reserver(let e, let c): Text(Rencontres.libelleRendezVous(e, c) + " · pour \(r.elevePrenom)")
            case .annuler(let e, let c): Text(Rencontres.libelleRendezVous(e, c))
            }
        }
    }

    private var titreConfirmation: String {
        if case .annuler = action { return "Annuler ce rendez-vous ?" }
        return "Réserver ce rendez-vous ?"
    }

    /// Demande l'entrée en visio : le serveur juge (salle d'attente, fenêtre, droit) et ne rend le jeton qu'une fois admis.
    @MainActor
    private func rejoindre(_ c: CreneauVu) async {
        envoi = true
        erreur = nil
        attente = nil
        attenteDe = nil
        defer { envoi = false }
        await essai(c.id)
    }

    @MainActor
    private func essai(_ creneauId: String) async {
        do {
            switch VisioRdv.issue(try await modele.client!.rejoindreVisio(creneauId)) {
            case .enAttente: attente = VisioRdv.messageAttente; attenteDe = creneauId
            case .entree(let url, let jeton): attente = nil; attenteDe = nil; entree = EntreeSalle(url: url, jeton: jeton)
            case .refus(let m): attente = nil; attenteDe = nil; erreur = m
            }
        } catch ErreurApi.nonAuthentifie {
            attenteDe = nil
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            attenteDe = nil
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            attente = nil; attenteDe = nil
            erreur = Rencontres.messageCoupure
        } catch {
            attente = nil; attenteDe = nil
            erreur = VisioRdv.messageErreur(error)
        }
    }

    @MainActor
    private func executer(reserver: Bool, creneau c: CreneauVu) async {
        envoi = true
        erreur = nil
        defer { envoi = false; action = nil; version += 1 }
        do {
            let intention = reserver ? Rencontres.intentionReserver(creneauId: c.id, eleveId: r.eleveId) : Rencontres.intentionAnnuler(creneauId: c.id)
            let rdv = try await modele.cles.executer(intention) { (k: String) async throws -> RendezVous in
                if reserver { return try await modele.client!.reserverCreneau(c.id, eleveId: r.eleveId, cle: k) }
                return try await modele.client!.annulerCreneau(c.id, cle: k)
            }
            resultat = Rencontres.libelleResultat(rdv)
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = Rencontres.messageCoupure
        } catch {
            // « Ce créneau vient d'être pris », « vous avez déjà un rendez-vous à cette heure » : message du serveur.
            erreur = error.localizedDescription
        }
    }
}
#endif
