#if os(iOS)
import ScolIACore
import SwiftUI

private func lue<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

let ecranSortieDemande = EcranDeclare(.sortieDemande) { EcranSortieDemande(modele: $0.modele) }

/// Famille : demander une sortie exceptionnelle et suivre la réponse (socle 14, AS3).
struct EcranSortieDemande: View {
    let modele: AppModele
    @State private var enfant: EnfantFamille?
    @State private var jour = ""
    @State private var creneau = "midi"
    @State private var motif = ""
    @State private var envoi = false
    @State private var erreur: String?
    @State private var version = 0

    var body: some View {
        Form {
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Section("Enfant") {
                Chargeur(modele: modele, cle: "sortie-enfants", charger: {
                    lue(try await modele.client!.mesEnfants().filter { $0.peutAutoriserSorties == true })
                }) { l, _ in
                    if l.isEmpty { Text("Aucun enfant pour qui vous pouvez autoriser une sortie.") }
                    ForEach(l) { e in
                        Button((enfant?.id == e.id ? "✓ " : "") + "\(e.prenom) \(e.nom)") { enfant = e }
                    }
                }
            }
            if let choisi = enfant {
                OptionsSortie(modele: modele, eleveId: choisi.id).id(choisi.id)
                Section("Demande") {
                    TextField("Jour (AAAA-MM-JJ)", text: $jour)
                    Picker("Moment", selection: $creneau) {
                        ForEach(SortieDemande.creneaux, id: \.self) { Text(SortieDemande.libelleCreneau($0)).tag($0) }
                    }
                    TextField("Motif", text: $motif)
                    Button("Envoyer la demande") { Task { await envoyer(choisi) } }
                        .disabled(envoi || SortieDemande.corps(jour: jour, creneau: creneau, motif: motif) == nil)
                }
                Section("Mes demandes") {
                    Chargeur(modele: modele, cle: "sortie-demandes|\(choisi.id)|\(version)", charger: {
                        lue(try await modele.client!.demandesSortie(choisi.id))
                    }) { l, _ in
                        if l.isEmpty { Text("Aucune demande pour le moment.") }
                        ForEach(l) { d in
                            Ligne(titre: "\(d.jour) · \(SortieDemande.libelleCreneau(d.creneau)) · \(SortieDemande.libelleStatut(d.statut))", detail: d.motif)
                            if d.statut != "refusee" {
                                Button("Annuler cette demande", role: .destructive) { Task { await annuler(choisi, d.id) } }
                            }
                        }
                    }
                }
            }
        }
        .navigationTitle("Sortie exceptionnelle")
        .masqueSiCapture()
    }

    @MainActor
    private func annuler(_ choisi: EnfantFamille, _ demande: String) async {
        erreur = nil
        do {
            try await modele.client!.annulerDemandeSortie(choisi.id, demande)
            version += 1
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch {
            erreur = error.localizedDescription
        }
    }

    @MainActor
    private func envoyer(_ choisi: EnfantFamille) async {
        guard let corps = SortieDemande.corps(jour: jour, creneau: creneau, motif: motif) else { return }
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            _ = try await modele.cles.executer(SortieDemande.intention(choisi.id, corps)) { (k: String) in try await modele.client!.demanderSortie(choisi.id, corps, cle: k) }
            motif = ""
            version += 1
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            erreur = error.localizedDescription
        }
    }
}

/// Options de sortie permanentes (AS2).
private struct OptionsSortie: View {
    let modele: AppModele
    let eleveId: String
    @State private var choix: ChoixSortie?
    @State private var matin = false
    @State private var midi = false
    @State private var soir = false
    @State private var message: String?

    var body: some View {
        Section("Sorties autorisées") {
            if let m = message { Text(m) }
            if let c = choix {
                if c.interdit {
                    Text("Les sorties sont interdites par l'établissement pour cet élève.")
                } else if !c.modifiable {
                    Text("Ces options se choisissent par un responsable autorisé.")
                } else {
                    if !c.saisi { Text("Aucun choix enregistré : rien n'est ouvert pour le moment.") }
                    if c.permisMatin { Toggle("Quitter après le dernier cours du matin", isOn: $matin) }
                    if c.permisMidi { Toggle("Sortir le midi", isOn: $midi) }
                    if c.permisSoir { Toggle("Quitter après le dernier cours de la journée", isOn: $soir) }
                    Button("Enregistrer mes choix") { Task { await enregistrer() } }
                }
            }
        }
        .task { await charger() }
    }

    @MainActor
    private func charger() async {
        do {
            let c = try await modele.client!.choixSortie(eleveId)
            choix = c
            matin = c.matin
            midi = c.midi
            soir = c.soir
        } catch {
            message = error.localizedDescription
        }
    }

    @MainActor
    private func enregistrer() async {
        do {
            try await modele.client!.enregistrerChoixSortie(eleveId, ChoixSortieBody(matin: matin, midi: midi, soir: soir))
            message = "Choix enregistré."
            await charger()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch {
            message = error.localizedDescription
        }
    }
}

let ecranControleSortie = EcranDeclare(.controleSortie) { EcranControleSortie(modele: $0.modele) }

/// Contrôle au portail par le numéro de carte : le serveur rend le verdict (AS5).
struct EcranControleSortie: View {
    let modele: AppModele
    @State private var numero = ""
    @State private var creneau = "midi"
    @State private var verdict: VerdictPortail?
    @State private var envoi = false
    @State private var erreur: String?

    var body: some View {
        Form {
            if let e = erreur { Section { MessageErreur(texte: e) } }
            Section {
                Picker("Moment", selection: $creneau) {
                    ForEach(SortieDemande.creneaux, id: \.self) { Text(SortieDemande.libelleCreneau($0)).tag($0) }
                }
                TextField("Numéro de carte", text: $numero)
                Button("Contrôler") { Task { await controler() } }
                    .disabled(envoi || numero.trimmingCharacters(in: .whitespaces).isEmpty)
            }
            if let v = verdict {
                Section {
                    Text(ControleSortie.titre(v)).font(Academie.police(.headline)).accessibilityAddTraits(.updatesFrequently)
                    if let m = v.motif, !m.isEmpty { Text(m) }
                }
            }
        }
        .navigationTitle("Contrôle au portail")
        .masqueSiCapture()
    }

    @MainActor
    private func controler() async {
        envoi = true
        erreur = nil
        verdict = nil
        defer { envoi = false }
        do {
            verdict = try await modele.client!.controlerCarte(PassageCarteBody(numero: numero.trimmingCharacters(in: .whitespaces), creneau: creneau))
            numero = ""
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = "Pas de réseau : contrôlez sur la liste papier de la vie scolaire."
        } catch {
            erreur = error.localizedDescription
        }
    }
}
#endif
