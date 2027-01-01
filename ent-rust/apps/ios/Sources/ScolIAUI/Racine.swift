#if os(iOS)
import ScolIACore
import SwiftUI

/// Aiguillage : rattachement → connexion → verrou → enrôlement → onglets selon le rôle.
public struct RacineScolIA: View {
    @Bindable var modele: AppModele
    @Environment(\.scenePhase) private var phase
    @State private var arrierePlan: Date?

    public init(modele: AppModele) { self.modele = modele }

    /// Une identité existante doit d'abord se connecter (et se déverrouiller) : l'écran s'ouvre ensuite.
    private func invitationVisible(_ inv: InvitationEnCours) -> Bool {
        if inv.apercu?.identiteExistante != true { return true }
        if case .connecte = modele.etat { return !modele.verrouille }
        return false
    }

    public var body: some View {
        Group {
            if let m = modele.miseAJourRequise {
                EcranMiseAJour(message: m, modele: modele)
            } else if modele.actif == nil {
                EcranRattachement(modele: modele)
            } else if let inv = modele.invitation, invitationVisible(inv) {
                EcranInvitation(modele: modele, inv: inv)
            } else {
                switch modele.etat {
                case .deconnecte where modele.fichesHorsSession:
                    EcranFichesHorsSession(modele: modele)
                case .deconnecte, .secondFacteur:
                    EcranConnexion(modele: modele)
                case .connecte(let me, let espace):
                    if modele.verrouille {
                        EcranVerrou(modele: modele)
                    } else if espace.enrolementRequis {
                        EcranEnrolement(modele: modele)
                    } else if let porte = modele.ouverture?.porteFermee {
                        EcranPorteFermee(modele: modele, porte: porte)
                    } else {
                        Coquille(modele: modele, me: me, espace: Ouverture.appliquer(espace, modele.ouverture))
                            .task { await modele.lireOuverture() }
                    }
                }
            }
        }
        .alert("Se déconnecter ?", isPresented: Binding(get: { modele.deconnexionAConfirmer != nil },
                                                      set: { if !$0 { modele.deconnexionAConfirmer = nil } })) {
            Button("Se déconnecter quand même", role: .destructive) { modele.confirmerDeconnexion() }
            Button("Rester connecté", role: .cancel) { modele.deconnexionAConfirmer = nil }
        } message: {
            Text("\(modele.deconnexionAConfirmer ?? 0) saisie(s) ou pointage(s) pas encore envoyé(s) seront perdus.")
        }
        // Texte sans style explicite : Inter (les styles nommés passent par `Academie.police`).
        .font(Academie.police(.body))
        .task { modele.appareilSansVerrou = Verrou.appareilSansCode() }
        // Lien d'invitation (Universal Link https://<etab>.scolia.fr/rejoindre?invitation=…).
        .onOpenURL { modele.rattacher($0.absoluteString) }
        .onChange(of: phase) { _, nouvelle in
            switch nouvelle {
            case .background: arrierePlan = Date()
            case .active:
                modele.auPremierPlan()
                // M5 : recalculé à chaque retour (connexion fraîche comprise, réglage changé entre-temps).
                modele.appareilSansVerrou = Verrou.appareilSansCode()
                if let t = arrierePlan, Date().timeIntervalSince(t) > Verrou.delai {
                    modele.verrouille = true
                    modele.fichesHorsSession = false
                }
                arrierePlan = nil
            default: break
            }
        }
        // Masque le contenu dans le sélecteur d'applis (données d'élèves).
        .overlay { if phase != .active { Color(.systemBackground).ignoresSafeArea() } }
    }
}

/// L'ENT n'est pas encore ouvert à cette personne : une page claire, jamais une suite d'erreurs.
struct EcranPorteFermee: View {
    let modele: AppModele
    let porte: PorteFermee

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    Text("Votre compte est prêt.")
                    Text(porte.message ?? "")
                    if let d = Ouverture.datePrevue(porte) { Text(d) }
                }
                Section { Button("Se déconnecter") { modele.deconnexion() }.disabled(modele.occupe) }
            }
            .navigationTitle("Bientôt ouvert")
            .refreshable { await modele.lireOuverture() }
        }
    }
}

struct EcranRattachement: View {
    @Bindable var modele: AppModele
    @State private var saisie = ""
    @State private var scanner = false

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    Text("Ouvrez le lien d'invitation reçu par e-mail ou SMS, ou scannez le QR code remis par l'établissement.")
                    Button("Scanner un QR code") { scanner = true }
                }
                Section("Adresse de l'établissement") {
                    TextField("lpnb.scolia.fr", text: $saisie)
                        .textInputAutocapitalization(.never)
                        .autocorrectionDisabled()
                        .keyboardType(.URL)
                    Button("Continuer") { modele.rattacher(saisie) }
                        .disabled(saisie.isEmpty || modele.occupe)
                    // Recherche par nom ou ville : API d'annuaire public manquante (docs/MOBILE.md).
                    Text("Recherche par nom ou ville : bientôt disponible.").font(Academie.police(.footnote)).foregroundStyle(.secondary)
                }
                if let e = modele.erreur { Section { MessageErreur(texte: e) } }
                if !modele.rattachements.isEmpty {
                    Section("Mes établissements") {
                        ForEach(modele.rattachements) { r in Button(r.nom ?? r.slug) { modele.choisir(r) } }
                    }
                }
            }
            .navigationTitle("Rejoindre")
            .sheet(isPresented: $scanner) {
                ScannerQR { code in
                    scanner = false
                    modele.rattacher(code)
                }
                .ignoresSafeArea()
            }
        }
    }
}

struct EcranConnexion: View {
    @Bindable var modele: AppModele
    @State private var email = ""
    @State private var mdp = ""
    @State private var avecMotDePasse = false
    @State private var confirmerOubli = false

    var body: some View {
        NavigationStack {
            Form {
                if case .secondFacteur(let defi) = modele.etat {
                    Section {
                        Text("Mot de passe accepté. Confirmez avec votre passkey.")
                        Button("Utiliser ma passkey") { modele.secondFacteur(defi) }.disabled(modele.occupe)
                    }
                } else {
                    Section {
                        TextField("Adresse e-mail", text: $email)
                            .textContentType(.username)
                            .keyboardType(.emailAddress)
                            .textInputAutocapitalization(.never)
                            .autocorrectionDisabled()
                        Button("Se connecter avec une passkey") { modele.connexionPasskey(email) }
                            .disabled(email.isEmpty || modele.occupe)
                    }
                    Section {
                        if avecMotDePasse {
                            SecureField("Mot de passe", text: $mdp).textContentType(.password)
                            Button("Se connecter") {
                                modele.connexionMotDePasse(email, mdp)
                                mdp = ""
                            }
                            .disabled(email.isEmpty || mdp.isEmpty || modele.occupe)
                        } else {
                            Button("Pas encore de passkey ? Utiliser mon mot de passe") { avecMotDePasse = true }
                        }
                    }
                }
                if let e = modele.erreur { Section { MessageErreur(texte: e) } }
                AccesFichesSecours(modele: modele)
                if let base = modele.actif?.baseURL {
                    // Ces pages s'ouvrent dans le navigateur : la réinitialisation passe par un lien reçu par e-mail.
                    Section {
                        Link("Mot de passe oublié ?", destination: base.appendingPathComponent("mot-de-passe-oublie"))
                        Link("Mentions légales", destination: base.appendingPathComponent("mentions-legales"))
                        Link("Confidentialité", destination: base.appendingPathComponent("confidentialite"))
                    }
                }
                Section {
                    Button("Retirer cet établissement de l'appli", role: .destructive) { confirmerOubli = true }
                }
            }
            .navigationTitle(modele.actif?.nom ?? modele.actif?.slug ?? "ScolIA")
            .onAppear { if email.isEmpty { email = modele.dernierEmail } }
            .confirmationDialog("Retirer cet établissement ?", isPresented: $confirmerOubli, titleVisibility: .visible) {
                Button("Retirer", role: .destructive) { if let a = modele.actif { modele.oublier(a) } }
            } message: {
                let perdues = modele.actif.map { modele.saisiesDe($0) } ?? 0
                Text("La session et les données gardées sur ce téléphone pour cet établissement seront effacées."
                     + (perdues > 0 ? " \(perdues) saisie(s) ou pointage(s) pas encore envoyé(s) seront perdus." : ""))
            }
            .overlay { if modele.occupe { ProgressView().accessibilityLabel("Connexion en cours") } }
        }
    }
}

struct EcranVerrou: View {
    @Bindable var modele: AppModele

    var body: some View {
        VStack(spacing: 16) {
            Image(systemName: "lock.fill").font(Academie.police(.largeTitle)).accessibilityHidden(true)
            Text("ScolIA est verrouillée").font(Academie.police(.title2)).accessibilityAddTraits(.isHeader)
            Button("Déverrouiller") { Task { await deverrouiller() } }.buttonStyle(.borderedProminent)
        }
        .task { await deverrouiller() }
    }

    private func deverrouiller() async {
        if await Verrou.deverrouiller() { modele.verrouille = false }
    }
}

/// 426 : version refusée par le serveur. Seule sortie : la fiche de l'appli dans l'App Store.
struct EcranMiseAJour: View {
    let message: String
    let modele: AppModele
    @Environment(\.openURL) private var ouvrir

    var body: some View {
        VStack(spacing: 16) {
            Image(systemName: "arrow.down.app").font(Academie.police(.largeTitle)).accessibilityHidden(true)
            Text("Mise à jour nécessaire").font(Academie.police(.title2)).accessibilityAddTraits(.isHeader)
            Text(message).multilineTextAlignment(.center)
            Text("Vos données restent sur le serveur de l'établissement : rien n'est perdu.")
                .font(Academie.police(.footnote)).multilineTextAlignment(.center)
            Button("Mettre à jour") {
                // Fiche de l'appli : `itms-apps://` ouvre l'App Store ; l'identifiant viendra avec la publication (MB14).
                if let u = URL(string: "itms-apps://apps.apple.com/app/scolia") { ouvrir(u) }
            }
            .buttonStyle(.borderedProminent)
            ForEach(modele.rattachements.filter { $0.id != modele.actif?.id }) { r in
                Button("Passer à \(r.nom ?? r.slug)") { modele.choisir(r) }
            }
        }
        .padding()
    }
}

/// Bandeau de sécurité (M3, M5) : informe sans bloquer.
struct BandeauAvertissement: View {
    let avertissement: Avertissement
    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(avertissement.titre).font(Academie.police(.subheadline).bold())
            Text(avertissement.texte).font(Academie.police(.footnote))
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(10)
        .background(.yellow.opacity(0.2), in: RoundedRectangle(cornerRadius: 8))
        .accessibilityElement(children: .combine)
    }
}

/// Passkey obligatoire (D-009) : seul écran accessible tant qu'elle n'est pas créée.
struct EcranEnrolement: View {
    @Bindable var modele: AppModele
    @State private var mdp = ""

    var body: some View {
        NavigationStack {
            Form {
                Text("Votre établissement demande une passkey : elle remplace le mot de passe et protège votre compte.")
                SecureField("Mot de passe actuel", text: $mdp).textContentType(.password)
                Button("Créer ma passkey") {
                    modele.enroler(mdp)
                    mdp = ""
                }
                .disabled(mdp.isEmpty || modele.occupe)
                if let e = modele.erreur { MessageErreur(texte: e) }
                Button("Se déconnecter", role: .destructive) { modele.deconnexion() }
            }
            .navigationTitle("Créer votre passkey")
        }
    }
}

/// Onglets selon le rôle. Au-delà de 5, iOS regroupe automatiquement dans « Plus ».
struct Coquille: View {
    @Bindable var modele: AppModele
    let me: Me
    let espace: Espace
    @State private var courant: Module = .accueil
    @State private var aideDe: Module?

    var body: some View {
        TabView(selection: $courant) {
            ForEach(espace.modules) { m in
                NavigationStack {
                    EcranModule(module: m, modele: modele, me: me, espace: espace, ouvrir: { courant = $0 })
                        .navigationTitle(Portail.traduire(modele.dictionnaire, m.titre))
                        // Titre compact, comme sur Android : le grand titre coupait « Mon planning de servi… ».
                        .navigationBarTitleDisplayMode(.inline)
                        .safeAreaInset(edge: .top) {
                            VStack(spacing: 6) {
                                ForEach(Avertissement.pour(me, appareilSansVerrou: modele.appareilSansVerrou), id: \.self) {
                                    BandeauAvertissement(avertissement: $0)
                                }
                                // Panne ou maintenance annoncée : le détail est dans « Aide ».
                                if let b = modele.ouverture?.service, let titre = b.titre {
                                    Button { courant = .aide } label: {
                                        Text(titre).font(.footnote).frame(maxWidth: .infinity, alignment: .leading)
                                    }
                                    .foregroundStyle((b.panne ?? false) ? Color.red : Color.primary)
                                }
                                if let b = Ouverture.bandeau(m.id, modele.ouverture) {
                                    Text(b).font(.footnote).frame(maxWidth: .infinity, alignment: .leading)
                                }
                            }
                            .padding(.horizontal)
                        }
                        .toolbar {
                            ToolbarItem(placement: .topBarTrailing) {
                                Button { aideDe = m } label: { Image(systemName: "questionmark.circle") }.accessibilityLabel("Aide sur cet écran")
                            }
                        }
                }
                .tabItem { Label(Portail.traduire(modele.dictionnaire, m.titre), systemImage: m.symbole) }
                .tag(m)
            }
        }
        .sheet(item: $aideDe) { m in AideDeLEcran(modele: modele, module: m, toutVoir: { courant = .aide }) }
        // Toucher d'une notification : on ouvre l'écran visé si la personne y a droit, sinon « Mes notifications ».
        .onChange(of: modele.cibleNotification) { _, _ in ouvrirCibleNotification() }
        .onAppear { ouvrirCibleNotification() }
    }

    private func ouvrirCibleNotification() {
        guard let cible = modele.cibleNotification else { return }
        if let m = OuverturePush.moduleDans(cible, espace.modules) { courant = m }
        modele.cibleNotification = nil
    }
}

struct MessageErreur: View {
    let texte: String
    var body: some View {
        Text(texte)
            .foregroundStyle(.red)
            .accessibilityAddTraits(.updatesFrequently)
            .onAppear { UIAccessibility.post(notification: .announcement, argument: texte) }
    }
}
#endif
