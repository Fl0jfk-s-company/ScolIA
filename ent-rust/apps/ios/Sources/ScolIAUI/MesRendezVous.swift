#if os(iOS)
import ScolIACore
import SwiftUI

let ecranMesRendezVous = EcranDeclare(.mesRendezVous) { EcranMesRendezVous(modele: $0.modele, famille: $0.espace.profil == .famille) }

/// Geste en attente de confirmation.
private struct ConfirmationRdv {
    let titre: String
    let texte: String
    let succes: String
    let action: @MainActor () async throws -> Void
}

/// « Ma soirée » (socle 19, AG5) : les rendez-vous de campagne à venir de la personne qui reçoit.
private struct MaSoiree: View {
    let modele: AppModele

    var body: some View {
        Form {
            Chargeur(modele: modele, cle: "rdv-soiree", charger: {
                Lecture(valeur: try await modele.client!.maSoiree(), horsLigne: false, horodatage: Date())
            }) { lignes, _ in
                if lignes.isEmpty { Text("Aucun rendez-vous de campagne à venir.") }
                ForEach(Array(lignes.enumerated()), id: \.offset) { Text(CampagnesRdv.libelleSoiree($0.element)) }
            }
        }
    }
}

/// Mes rendez-vous (socle 19, AG4), miroir de `MesRendezVous.kt`. Lecture directe, rien sur l'appareil ; gestes confirmés.
struct EcranMesRendezVous: View {
    let modele: AppModele
    let famille: Bool
    @State private var version = 0
    @State private var demander = false
    @State private var envoi = false
    @State private var info: String?
    @State private var erreur: String?
    @State private var aConfirmer: ConfirmationRdv?

    var body: some View {
        Form {
            Section {
                if let i = info { Text(i) }
                if let e = erreur { MessageErreur(texte: e) }
                if famille {
                    Button("Demander un rendez-vous") { demander = true }
                    NavigationLink("Réunions et campagnes ouvertes") {
                        AvecEnfants(modele: modele) { enfant in
                            CampagnesOuvertes(modele: modele, enfant: enfant) { version += 1 }
                                .id(enfant.id)
                        }
                        .navigationTitle("Campagnes ouvertes")
                        .masqueSiCapture()
                    }
                }
                if !famille {
                    NavigationLink("Ma soirée de rendez-vous") {
                        MaSoiree(modele: modele).navigationTitle("Ma soirée").masqueSiCapture()
                    }
                }
                Button("Actualiser") { version += 1 }.disabled(envoi)
            }
            Chargeur(modele: modele, cle: "rdv-\(version)", charger: {
                Lecture(valeur: MesRendezVous.trier(try await modele.client!.mesRendezVous()), horsLigne: false, horodatage: Date())
            }) { liste, _ in
                if liste.isEmpty { Text("Aucun rendez-vous. Vos rendez-vous et vos demandes apparaîtront ici.") }
                ForEach(liste) { r in
                    CarteRdv(modele: modele, rdv: r, envoi: envoi) { aConfirmer = $0 }
                }
            }
        }
        .navigationTitle("Mes rendez-vous")
        .masqueSiCapture()
        .confirmationDialog(aConfirmer?.titre ?? "", isPresented: Binding(get: { aConfirmer != nil }, set: { if !$0 { aConfirmer = nil } }),
                            titleVisibility: .visible, presenting: aConfirmer) { c in
            Button("Confirmer") { agir(c) }
            Button("Retour", role: .cancel) {}
        } message: { c in
            Text(c.texte)
        }
        .sheet(isPresented: $demander) {
            NavigationStack {
                AvecEnfants(modele: modele) { enfant in
                    DemandeRendezVous(modele: modele, enfant: enfant) {
                        demander = false
                        info = "Demande envoyée."
                        version += 1
                    }
                    .id(enfant.id)
                }
                .navigationTitle("Demander un rendez-vous")
                .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Fermer") { demander = false } } }
                .masqueSiCapture()
            }
        }
    }

    private func agir(_ c: ConfirmationRdv) {
        Task { @MainActor in
            envoi = true
            info = nil
            erreur = nil
            defer { envoi = false }
            do {
                try await c.action()
                info = c.succes
                version += 1
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch ErreurApi.horsLigne {
                erreur = "Pas de réseau : l'action n'est peut-être pas passée. Actualisez avant de recommencer."
            } catch {
                erreur = error.localizedDescription
                version += 1 // refus du serveur (créneau pris, trop tard) : la carte montre l'état réel
            }
        }
    }
}

private struct CarteRdv: View {
    let modele: AppModele
    let rdv: RdvIndividuel
    let envoi: Bool
    let confirmer: (ConfirmationRdv) -> Void
    @State private var motif = ""
    @State private var erreur: String?
    @State private var lignes = Array(repeating: SaisieCreneauRdv(), count: MesRendezVous.creneauxMax)

    var body: some View {
        let actions = MesRendezVous.actions(rdv)
        let horaire = MesRendezVous.horaire(rdv)
        Section(MesRendezVous.titre(rdv)) {
            Text([MesRendezVous.libelleStatut(rdv.statut), rdv.restreint ? "Confidentiel" : "", rdv.obligatoire ? "Convocation" : ""]
                .filter { !$0.isEmpty }.joined(separator: " · ")).bold()
            Text(MesRendezVous.detail(rdv)).font(.subheadline)
            if !horaire.isEmpty { Text(horaire) }
            if let m = rdv.motifDernierFait { Text("Motif : \(m)") }
            if rdv.informeSeulement { Text("Vous êtes informé de ce rendez-vous ; l'autre responsable ou l'élève y participe.") }
            if actions.contains(.choisir) {
                ForEach(rdv.propositions) { p in
                    Button("Choisir : \(MesRendezVous.moment(p.debut))") { choisir(p) }.disabled(envoi)
                }
            }
            if actions.contains(.proposer) {
                Text("Proposez jusqu'à trois créneaux (heures de Paris).")
                ForEach(lignes.indices, id: \.self) { i in
                    HStack {
                        TextField("Jour jj/mm/aaaa", text: $lignes[i].jour)
                        TextField("De hh:mm", text: $lignes[i].debut)
                        TextField("À hh:mm", text: $lignes[i].fin)
                    }
                }
                Button("Proposer ces créneaux") { proposer() }.disabled(envoi)
            }
            if actions.contains(.marquer) {
                Button("Marquer comme tenu") { marquer("honore", "Marquer comme tenu", "Rendez-vous marqué comme tenu.") }.disabled(envoi)
                Button("Personne n'est venu") { marquer("non_venu", "Personne n'est venu", "Absence signalée.") }.disabled(envoi)
            }
            if !actions.isDisjoint(with: [.empechement, .refuser, .annuler]) {
                TextField("Motif", text: $motif)
            }
            if let e = erreur { MessageErreur(texte: e) }
            if actions.contains(.empechement) {
                Button("Je ne peux plus") {
                    avecMotif(.empechement, "Prévenir que vous ne pouvez plus ?", "L'hôte est prévenu.") { client, id, m, k in
                        try await client.empechementRdv(id, motif: m, cle: k)
                    }
                }.disabled(envoi)
            }
            if actions.contains(.refuser) {
                Button("Refuser", role: .destructive) {
                    avecMotif(.refuser, "Refuser cette demande ?", "Demande refusée.") { client, id, m, k in
                        try await client.refuserRdv(id, motif: m, cle: k)
                    }
                }.disabled(envoi)
            }
            if actions.contains(.annuler) {
                Button("Annuler le rendez-vous", role: .destructive) {
                    avecMotif(.annuler, "Annuler ce rendez-vous ?", "Rendez-vous annulé.") { client, id, m, k in
                        try await client.annulerRdv(id, motif: m, cle: k)
                    }
                }.disabled(envoi)
            }
        }
    }

    private func choisir(_ p: PropositionRdv) {
        let id = rdv.id
        confirmer(ConfirmationRdv(titre: "Choisir ce créneau ?", texte: MesRendezVous.moment(p.debut), succes: "Rendez-vous confirmé.") {
            try await modele.cles.executer("rdv-choisir:\(id):\(p.id)") { (k: String) in
                try await modele.client!.choisirCreneauRdv(id, propositionId: p.id, cle: k)
            }
        })
    }

    private func proposer() {
        erreur = MesRendezVous.erreurCreneaux(lignes)
        guard let corps = MesRendezVous.creneaux(lignes) else { return }
        let id = rdv.id
        let texte = corps.creneaux.map { MesRendezVous.moment($0.debut) }.joined(separator: "\n")
        confirmer(ConfirmationRdv(titre: "Proposer ces créneaux ?", texte: texte, succes: "Créneaux proposés.") {
            try await modele.cles.executer("rdv-creneaux:\(id):\(corps.hashValue)") { (k: String) in
                try await modele.client!.proposerCreneauxRdv(id, corps, cle: k)
            }
        })
    }

    private func marquer(_ issue: String, _ libelle: String, _ succes: String) {
        let id = rdv.id
        confirmer(ConfirmationRdv(titre: "\(libelle) ?", texte: MesRendezVous.titre(rdv), succes: succes) {
            try await modele.cles.executer("rdv-marquer:\(id):\(issue)") { (k: String) in
                try await modele.client!.marquerRdv(id, issue: issue, cle: k)
            }
        })
    }

    private func avecMotif(_ action: ActionRdv, _ titre: String, _ succes: String,
                           _ bloc: @escaping @Sendable (ApiClient, String, String, String) async throws -> Void) {
        erreur = MesRendezVous.erreurMotif(rdv, action, motif)
        guard erreur == nil else { return }
        let saisi = motif
        let id = rdv.id
        let texte = [MesRendezVous.titre(rdv), MesRendezVous.horaire(rdv)].filter { !$0.isEmpty }.joined(separator: ", ")
        confirmer(ConfirmationRdv(titre: titre, texte: texte, succes: succes) {
            let client = modele.client!
            try await modele.cles.executer("rdv-\(action.rawValue):\(id):\(saisi.hashValue)") { (k: String) in
                try await bloc(client, id, saisi, k)
            }
        })
    }
}

private struct CampagnesOuvertes: View {
    let modele: AppModele
    let enfant: EnfantFamille
    let change: () -> Void
    @State private var ouverte: String?
    @State private var version = 0
    @State private var envoi = false
    @State private var info: String?
    @State private var erreur: String?
    @State private var aConfirmer: ConfirmationRdv?

    var body: some View {
        Form {
            Section("Pour \(enfant.prenom)") {
                if let i = info { Text(i) }
                if let e = erreur { MessageErreur(texte: e) }
                Chargeur(modele: modele, cle: "rdv-campagnes-\(enfant.id)-\(version)", charger: {
                    Lecture(valeur: try await modele.client!.campagnesOuvertes(enfant.id), horsLigne: false, horodatage: Date())
                }) { liste, _ in
                    if liste.isEmpty { Text("Aucune campagne ouverte pour \(enfant.prenom).") }
                    ForEach(liste) { c in
                        Text(c.nom).bold()
                        Text(CampagnesRdv.resume(c)).font(.subheadline)
                        Button("Voir les créneaux") { ouverte = c.id }
                    }
                }
            }
            if let campagne = ouverte {
                Section("Créneaux") {
                    Chargeur(modele: modele, cle: "rdv-creneaux-\(campagne)-\(enfant.id)-\(version)", charger: {
                        Lecture(valeur: CampagnesRdv.parHote(try await modele.client!.creneauxCampagne(campagne, eleveId: enfant.id)),
                                horsLigne: false, horodatage: Date())
                    }) { hotes, _ in
                        if hotes.isEmpty { Text("Aucun créneau à venir.") }
                        ForEach(hotes) { h in
                            Text(h.nom).bold()
                            if h.pris { Text("Rendez-vous pris") }
                            ForEach(h.reservables) { s in
                                Button("Réserver : \(CampagnesRdv.libelleCreneau(s))") { reserver(h, s) }.disabled(envoi)
                            }
                            if h.attentePossible {
                                Text("Complet.")
                                Button("Liste d'attente") { attendre(campagne, h) }.disabled(envoi)
                            }
                        }
                    }
                }
            }
        }
        .confirmationDialog(aConfirmer?.titre ?? "", isPresented: Binding(get: { aConfirmer != nil }, set: { if !$0 { aConfirmer = nil } }),
                            titleVisibility: .visible, presenting: aConfirmer) { c in
            Button("Confirmer") { agir(c) }
            Button("Retour", role: .cancel) {}
        } message: { c in
            Text(c.texte)
        }
    }

    private func reserver(_ h: HoteCampagne, _ s: CreneauCampagne) {
        let eleve = enfant.id
        aConfirmer = ConfirmationRdv(titre: "Réserver ce créneau ?",
                                     texte: "\(h.nom), \(CampagnesRdv.libelleCreneau(s)), pour \(enfant.prenom).",
                                     succes: "Rendez-vous réservé.") {
            try await modele.cles.executer("rdv-reserver:\(s.id):\(eleve)") { (k: String) in
                try await modele.client!.reserverCreneauCampagne(s.id, eleveId: eleve, cle: k)
            }
        }
    }

    private func attendre(_ campagne: String, _ h: HoteCampagne) {
        let eleve = enfant.id
        aConfirmer = ConfirmationRdv(titre: "S'inscrire en liste d'attente ?", texte: "\(h.nom), pour \(enfant.prenom).",
                                     succes: "Inscrit en liste d'attente : une place libérée vous sera proposée.") {
            try await modele.cles.executer("rdv-attente:\(campagne):\(h.hoteUserId):\(eleve)") { (k: String) in
                try await modele.client!.inscrireAttenteCampagne(campagne, hoteUserId: h.hoteUserId, eleveId: eleve, cle: k)
            }
        }
    }

    private func agir(_ c: ConfirmationRdv) {
        Task { @MainActor in
            envoi = true
            info = nil
            erreur = nil
            defer { envoi = false }
            do {
                try await c.action()
                info = c.succes
                version += 1
                change()
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch ErreurApi.horsLigne {
                erreur = "Pas de réseau : l'action n'est peut-être pas passée. Vérifiez « Mes rendez-vous » avant de recommencer."
            } catch {
                erreur = error.localizedDescription
                version += 1
            }
        }
    }
}

private struct DemandeRendezVous: View {
    let modele: AppModele
    let enfant: EnfantFamille
    let envoye: () -> Void
    @State private var hote = ""
    @State private var motif = "resultats"
    @State private var detail = ""
    @State private var modalite = "sur_place"
    @State private var accessibilite = false
    @State private var interprete = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var confirmer = false

    var body: some View {
        Form {
            Section("Pour \(enfant.prenom)") {
                Chargeur(modele: modele, cle: "rdv-hotes-\(enfant.id)", charger: {
                    Lecture(valeur: try await modele.client!.hotesRdv(enfant.id), horsLigne: false, horodatage: Date())
                }) { hotes, _ in
                    Picker("Personne à rencontrer", selection: $hote) {
                        Text("Choisissez…").tag("")
                        ForEach(hotes) { h in Text(MesRendezVous.libelleHote(h)).tag(h.userId) }
                    }
                }
                Picker("Sujet", selection: $motif) {
                    ForEach(MesRendezVous.motifs, id: \.self) { Text(MesRendezVous.libelleMotif($0)).tag($0) }
                }
                TextField("Précision (facultatif)", text: $detail)
                Picker("Modalité souhaitée", selection: $modalite) {
                    ForEach(MesRendezVous.modalites, id: \.self) { Text(MesRendezVous.libelleModalite($0)).tag($0) }
                }
                Toggle("J'ai besoin d'un lieu accessible", isOn: $accessibilite)
                Toggle("J'ai besoin d'un interprète", isOn: $interprete)
                if let e = erreur { MessageErreur(texte: e) }
                Button("Envoyer la demande") {
                    erreur = hote.isEmpty ? "Choisissez la personne à rencontrer." : nil
                    confirmer = !hote.isEmpty
                }
                .disabled(envoi)
                .accessibilityIdentifier("rdv-envoyer")
            }
        }
        .confirmationDialog("Demander ce rendez-vous ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Envoyer") { envoyer() }
            Button("Annuler", role: .cancel) {}
        }
    }

    private func envoyer() {
        guard let corps = MesRendezVous.demande(eleveId: enfant.id, hoteUserId: hote.isEmpty ? nil : hote, motif: motif, detail: detail,
                                                modalite: modalite, accessibilite: accessibilite, interprete: interprete) else { return }
        Task { @MainActor in
            envoi = true
            erreur = nil
            defer { envoi = false }
            do {
                try await modele.cles.executer("rdv-demande:\(corps.hashValue)") { (k: String) in
                    try await modele.client!.demanderRdv(corps, cle: k)
                }
                envoye()
            } catch ErreurApi.nonAuthentifie {
                modele.sessionPerdue()
            } catch ErreurApi.appliTropAncienne(let m) {
                modele.miseAJourRequise = m
            } catch ErreurApi.horsLigne {
                erreur = "Pas de réseau : la demande n'est peut-être pas partie. Vérifiez « Mes rendez-vous » avant de recommencer."
            } catch {
                erreur = error.localizedDescription
            }
        }
    }
}
#endif
