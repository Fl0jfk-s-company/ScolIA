package fr.scolia.mobile.app.ui

import android.content.Intent
import android.net.Uri
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Call
import androidx.compose.material.icons.filled.AccountCircle
import androidx.compose.material.icons.filled.Build
import androidx.compose.material.icons.filled.CheckCircle
import androidx.compose.material.icons.filled.DateRange
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Email
import androidx.compose.material.icons.filled.Home
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.List
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.Menu
import androidx.compose.material.icons.filled.Notifications
import androidx.compose.material.icons.filled.Person
import androidx.compose.material.icons.filled.Search
import androidx.compose.material.icons.filled.Star
import androidx.compose.material.icons.filled.Warning
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalUriHandler
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import com.journeyapps.barcodescanner.ScanContract
import com.journeyapps.barcodescanner.ScanOptions
import fr.scolia.mobile.app.ecrans.AccesFichesSecours
import fr.scolia.mobile.app.ecrans.FichesSecoursHorsSession
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ecrans.AideDeLEcran
import fr.scolia.mobile.app.ecrans.EcranModule
import fr.scolia.mobile.core.Aide
import fr.scolia.mobile.core.Avertissement
import fr.scolia.mobile.core.EtatConnexion
import fr.scolia.mobile.core.Module
import fr.scolia.mobile.core.Ouverture
import fr.scolia.mobile.core.Portail
import fr.scolia.mobile.core.PorteFermee

/** Aiguillage : rattachement → connexion → verrou → enrôlement → coquille selon le rôle. */
@Composable
fun RacineScolIA(modele: AppModele, onDeverrouiller: () -> Unit) {
    val actif = modele.actif
    val miseAJour = MiseAJour.requise
    val inv = modele.invitation
    // Une identité existante doit d'abord se connecter (et se déverrouiller) : l'écran s'ouvre ensuite.
    val invitationVisible = inv != null && (
        inv.apercu?.identiteExistante != true || (modele.etat is EtatConnexion.Connecte && !modele.verrouille)
        )
    when {
        miseAJour != null -> EcranMiseAJour(miseAJour, modele)
        actif == null -> EcranRattachement(modele)
        invitationVisible -> EcranInvitation(modele, inv!!)
        modele.etat is EtatConnexion.Deconnecte && modele.fichesHorsSession -> Page { FichesSecoursHorsSession(modele) }
        modele.etat is EtatConnexion.Deconnecte || modele.etat is EtatConnexion.SecondFacteur -> EcranConnexion(modele)
        modele.verrouille -> EcranVerrou(onDeverrouiller, modele.erreur)
        else -> {
            val c = modele.etat as EtatConnexion.Connecte
            val porte = modele.ouverture?.porteFermee
            LaunchedEffect(c.me) { if (!c.espace.enrolementRequis) modele.lireOuverture() }
            when {
                c.espace.enrolementRequis -> EcranEnrolement(modele)
                porte != null -> EcranPorteFermee(modele, porte)
                else -> Coquille(modele, c.copy(espace = Ouverture.appliquer(c.espace, modele.ouverture)))
            }
        }
    }
    modele.deconnexionAConfirmer?.let { n ->
        AlertDialog(
            onDismissRequest = { modele.deconnexionAConfirmer = null },
            title = { Text("Se déconnecter ?") },
            text = { Text("$n saisie(s) ou pointage(s) pas encore envoyé(s) seront perdus.") },
            confirmButton = { TextButton(onClick = { modele.confirmerDeconnexion() }) { Text("Se déconnecter quand même") } },
            dismissButton = { TextButton(onClick = { modele.deconnexionAConfirmer = null }) { Text("Rester connecté") } },
        )
    }
}

/** L'ENT n'est pas encore ouvert à cette personne : une page claire, jamais une suite d'erreurs. */
@Composable
private fun EcranPorteFermee(modele: AppModele, porte: PorteFermee) {
    Page {
        Titre("Bientôt ouvert")
        Text("Votre compte est prêt.")
        Text(porte.message)
        Ouverture.datePrevue(porte)?.let { Text(it) }
        OutlinedButton(onClick = { modele.deconnexion() }, enabled = !modele.occupe, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
            Text("Se déconnecter")
        }
    }
}

@Composable
private fun Page(contenu: @Composable () -> Unit) {
    Column(
        // Edge-to-edge : marges des barres système et du clavier.
        Modifier.fillMaxSize().safeDrawingPadding().verticalScroll(rememberScrollState()).padding(24.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) { contenu() }
}

/** Rattachement à un établissement : lien d'invitation, QR code, ou adresse (D-012). */
@Composable
fun EcranRattachement(modele: AppModele) {
    var saisie by rememberSaveable { mutableStateOf("") }
    val scanner = rememberLauncherForActivityResult(ScanContract()) { r -> r.contents?.let { modele.rattacher(it) } }
    Page {
        Titre("Rejoindre mon établissement")
        Text("Ouvrez le lien d'invitation reçu par e-mail ou SMS, ou scannez le QR code remis par l'établissement.")
        Button(
            onClick = {
                scanner.launch(
                    ScanOptions().setDesiredBarcodeFormats(ScanOptions.QR_CODE).setPrompt("Visez le QR code ScolIA").setBeepEnabled(false),
                )
            },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
        ) { Text("Scanner un QR code") }
        Spacer(Modifier.height(8.dp))
        OutlinedTextField(
            saisie, { saisie = it },
            label = { Text("Adresse de l'établissement") },
            supportingText = { Text("Exemple : lpnb.scolia.fr") },
            singleLine = true,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
            modifier = Modifier.fillMaxWidth(),
        )
        OutlinedButton(onClick = { modele.rattacher(saisie) }, enabled = !modele.occupe && saisie.isNotBlank(), modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
            Text("Continuer")
        }
        // Recherche par nom ou ville : API d'annuaire public manquante (docs/MOBILE.md).
        Text("Recherche par nom ou ville : bientôt disponible.")
        MessageErreur(modele.erreur)
        if (modele.rattachements.isNotEmpty()) {
            Titre("Mes établissements")
            modele.rattachements.forEach { r ->
                TextButton(onClick = { modele.choisir(r) }, modifier = Modifier.heightIn(min = 48.dp)) { Text(r.nom ?: r.slug) }
            }
        }
    }
}

/** Connexion : passkey d'abord (D-009), mot de passe en secours, session mobile (D-011). */
@Composable
fun EcranConnexion(modele: AppModele) {
    var email by rememberSaveable { mutableStateOf(modele.dernierEmail ?: "") }
    var mdp by remember { mutableStateOf("") }
    var avecMotDePasse by rememberSaveable { mutableStateOf(false) }
    val etat = modele.etat
    Page {
        Titre(modele.actif?.nom ?: modele.actif?.slug ?: "ScolIA")
        if (etat is EtatConnexion.SecondFacteur) {
            Text("Mot de passe accepté. Confirmez avec votre passkey.")
            Button(onClick = { modele.secondFacteur(etat.defi) }, enabled = !modele.occupe, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
                Text("Utiliser ma passkey")
            }
        } else {
            OutlinedTextField(
                email, { email = it },
                label = { Text("Adresse e-mail") },
                singleLine = true,
                keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email),
                modifier = Modifier.fillMaxWidth(),
            )
            Button(
                onClick = { modele.connexionPasskey(email) },
                enabled = !modele.occupe && email.isNotBlank(),
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
            ) { Text("Se connecter avec une passkey") }
            if (avecMotDePasse) {
                OutlinedTextField(
                    mdp, { mdp = it },
                    label = { Text("Mot de passe") },
                    singleLine = true,
                    visualTransformation = PasswordVisualTransformation(),
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
                    modifier = Modifier.fillMaxWidth(),
                )
                OutlinedButton(
                    onClick = { modele.connexionMotDePasse(email, mdp).also { mdp = "" } },
                    enabled = !modele.occupe && email.isNotBlank() && mdp.isNotEmpty(),
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
                ) { Text("Se connecter") }
            } else {
                TextButton(onClick = { avecMotDePasse = true }, modifier = Modifier.heightIn(min = 48.dp)) {
                    Text("Pas encore de passkey ? Utiliser mon mot de passe")
                }
            }
        }
        MessageErreur(modele.erreur)
        AccesFichesSecours(modele)
        modele.actif?.baseUrl?.let { base ->
            val liens = LocalUriHandler.current
            // Ces pages s'ouvrent dans le navigateur : la réinitialisation passe par un lien reçu par e-mail.
            TextButton(onClick = { liens.openUri(base.trimEnd('/') + "/mot-de-passe-oublie") }, modifier = Modifier.heightIn(min = 48.dp)) {
                Text("Mot de passe oublié ?")
            }
            TextButton(onClick = { liens.openUri(base.trimEnd('/') + "/mentions-legales") }, modifier = Modifier.heightIn(min = 48.dp)) {
                Text("Mentions légales")
            }
            TextButton(onClick = { liens.openUri(base.trimEnd('/') + "/confidentialite") }, modifier = Modifier.heightIn(min = 48.dp)) {
                Text("Confidentialité")
            }
        }
        var confirmerOubli by remember { mutableStateOf(false) }
        TextButton(onClick = { confirmerOubli = true }, modifier = Modifier.heightIn(min = 48.dp)) {
            Text("Retirer cet établissement de l'appli")
        }
        if (confirmerOubli) {
            val perdues = remember { modele.actif?.let { modele.saisiesDe(it) } ?: 0 }
            AlertDialog(properties = DIALOGUE_SECURISE, 
                onDismissRequest = { confirmerOubli = false },
                title = { Text("Retirer cet établissement ?") },
                text = {
                    Text(
                        "La session et les données gardées sur ce téléphone pour cet établissement seront effacées." +
                            if (perdues > 0) " $perdues saisie(s) ou pointage(s) pas encore envoyé(s) seront perdus." else "",
                    )
                },
                confirmButton = { TextButton(onClick = { confirmerOubli = false; modele.oublierEtablissement(modele.actif!!) }) { Text(if (perdues > 0) "Retirer quand même" else "Retirer") } },
                dismissButton = { TextButton(onClick = { confirmerOubli = false }) { Text("Annuler") } },
            )
        }
    }
}

@Composable
fun EcranVerrou(onDeverrouiller: () -> Unit, erreur: String? = null) {
    LaunchedEffect(Unit) { onDeverrouiller() }
    Page {
        Titre("ScolIA est verrouillée")
        Text("Déverrouillez avec votre empreinte, votre visage ou le code de l'appareil.")
        Button(onClick = onDeverrouiller, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text("Déverrouiller") }
        MessageErreur(erreur)
    }
}

/** Bandeau de sécurité (M3, M5) : informe sans bloquer. */
@Composable
private fun BandeauAvertissement(a: Avertissement, ouvrirCompte: (() -> Unit)?) {
    Column(
        Modifier.fillMaxWidth().padding(vertical = 4.dp).testTag("avertissement-${a.name}"),
    ) {
        // Titre et texte lus ensemble ; le bouton reste un élément distinct pour TalkBack.
        Column(Modifier.semantics(mergeDescendants = true) {}) {
            Text(a.titre, style = MaterialTheme.typography.titleSmall)
            Text(a.texte, style = MaterialTheme.typography.bodySmall)
        }
        if (ouvrirCompte != null) TextButton(onClick = ouvrirCompte) { Text("Ajouter une passkey") }
    }
}

/** 426 : version refusée par le serveur. Seule sortie : la fiche de l'appli dans le magasin. */
@Composable
fun EcranMiseAJour(message: String, modele: AppModele) {
    val contexte = LocalContext.current
    Page {
        Titre("Mise à jour nécessaire")
        Text(message)
        Text("Vos données restent sur le serveur de l'établissement : rien n'est perdu.")
        Button(
            onClick = {
                val fiche = Uri.parse("https://play.google.com/store/apps/details?id=${contexte.packageName}")
                runCatching { contexte.startActivity(Intent(Intent.ACTION_VIEW, fiche).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
            },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("mise_a_jour"),
        ) { Text("Mettre à jour") }
        if (modele.rattachements.size > 1) {
            Text("Ou changez d'établissement :")
            modele.rattachements.filter { it.baseUrl != modele.actif?.baseUrl }.forEach { r ->
                TextButton(onClick = { modele.choisir(r) }, modifier = Modifier.heightIn(min = 48.dp)) { Text(r.nom ?: r.slug) }
            }
        }
    }
}

/** Passkey obligatoire (D-009) : seul cet écran est accessible tant qu'elle n'est pas créée. */
@Composable
fun EcranEnrolement(modele: AppModele) {
    var mdp by remember { mutableStateOf("") }
    Page {
        Titre("Créer votre passkey")
        Text("Votre établissement demande une passkey : elle remplace le mot de passe et protège votre compte. Elle est enregistrée dans ce téléphone (ou votre gestionnaire de mots de passe).")
        OutlinedTextField(
            mdp, { mdp = it },
            label = { Text("Mot de passe actuel") },
            singleLine = true,
            visualTransformation = PasswordVisualTransformation(),
            modifier = Modifier.fillMaxWidth(),
        )
        Button(onClick = { modele.enroler(mdp).also { mdp = "" } }, enabled = !modele.occupe && mdp.isNotEmpty(), modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
            Text("Créer ma passkey")
        }
        MessageErreur(modele.erreur)
        TextButton(onClick = { modele.deconnexion() }) { Text("Se déconnecter") }
    }
}

/**
 * Icône d'un module d'après le nom neutre de sa déclaration. Un module neuf réutilise un nom existant
 * (`liste`, `personne`, `calendrier`, `modifier`…) : aucune ligne à ajouter pour lui ici.
 */
private val ICONES: Map<String, ImageVector> = mapOf(
    "accueil" to Icons.Filled.Home,
    "appel" to Icons.Filled.CheckCircle,
    "vie_scolaire" to Icons.Filled.Warning,
    "absences" to Icons.Filled.Info,
    "notes" to Icons.Filled.Star,
    "saisie_notes" to Icons.Filled.Edit,
    "agenda" to Icons.Filled.List,
    "edt" to Icons.Filled.DateRange,
    "messagerie" to Icons.Filled.Email,
    "signaler" to Icons.Filled.Lock,
    "materiel" to Icons.Filled.Build,
    "retards" to Icons.Filled.DateRange,
    "formulaires" to Icons.Filled.Edit,
    "aesh" to Icons.Filled.Person,
    "mes_amenagements" to Icons.Filled.CheckCircle,
    "eleves_amenages" to Icons.Filled.Person,
    "mes_convocations" to Icons.Filled.DateRange,
    "eleves" to Icons.Filled.Search,
    "mes_classes" to Icons.Filled.List,
    "profil" to Icons.Filled.AccountCircle,
    // Noms génériques pour les modules suivants.
    "calendrier" to Icons.Filled.DateRange,
    "notification" to Icons.Filled.Notifications,
    "liste" to Icons.Filled.List,
    "message" to Icons.Filled.Email,
    "modifier" to Icons.Filled.Edit,
    "personne" to Icons.Filled.Person,
    "video" to Icons.Filled.Call,
    "recherche" to Icons.Filled.Search,
    "valide" to Icons.Filled.CheckCircle,
    "alerte" to Icons.Filled.Warning,
    "aide" to Icons.Filled.Info,
)

fun icone(m: Module): ImageVector = ICONES[m.icone] ?: Icons.Filled.List

/** Coquille : barre du bas (4 onglets) + menu « Plus » pour les autres modules. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Coquille(modele: AppModele, connecte: EtatConnexion.Connecte) {
    val espace = connecte.espace
    // Module n'est plus une enum : on sauvegarde son identifiant et on le retrouve dans l'espace courant.
    val saverModule = remember(espace) {
        androidx.compose.runtime.saveable.Saver<Module, String>(
            save = { it.name },
            restore = { nom -> espace.modules.firstOrNull { it.name == nom } ?: espace.modules.first() },
        )
    }
    var courant by rememberSaveable(stateSaver = saverModule) { mutableStateOf(espace.modules.first()) }
    var menu by remember { mutableStateOf(false) }
    var aide by remember { mutableStateOf(false) }
    if (aide) AideDeLEcran(modele, courant, toutVoir = { aide = false; courant = Aide.MODULE }, fermer = { aide = false })
    BackHandler(enabled = courant != espace.modules.first()) { courant = espace.modules.first() }
    // Toucher d'une notification : on ouvre l'écran visé si la personne y a droit, sinon « Mes notifications ».
    val cibleNotification = modele.cibleNotification
    androidx.compose.runtime.LaunchedEffect(cibleNotification, espace) {
        if (cibleNotification != null) {
            fr.scolia.mobile.core.OuverturePush.moduleDans(cibleNotification, espace.modules)?.let { courant = it }
            modele.cibleNotification = null
        }
    }
    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(Portail.traduire(modele.dictionnaire, courant.titre)) },
                actions = {
                    TextButton({ aide = true }, Modifier.semantics { contentDescription = "Aide sur cet écran" }.testTag("aide-ouvrir")) { Text("?") }
                },
            )
        },
        bottomBar = {
            NavigationBar {
                espace.onglets.forEach { m ->
                    NavigationBarItem(
                        selected = courant == m,
                        onClick = { courant = m },
                        modifier = Modifier.testTag("module-${m.name}"),
                        icon = { Icon(icone(m), contentDescription = null) },
                        label = { Text(libelleOnglet(Portail.traduire(modele.dictionnaire, m.titre)), maxLines = 1) },
                    )
                }
                if (espace.autres.isNotEmpty()) {
                    NavigationBarItem(
                        selected = courant in espace.autres,
                        onClick = { menu = true },
                        icon = {
                            Icon(Icons.Filled.Menu, contentDescription = null)
                            DropdownMenu(expanded = menu, onDismissRequest = { menu = false }) {
                                espace.autres.forEach { m ->
                                    DropdownMenuItem(
                                        text = { Text(Portail.traduire(modele.dictionnaire, m.titre)) },
                                        modifier = Modifier.testTag("module-${m.name}"),
                                        leadingIcon = { Icon(icone(m), contentDescription = null) },
                                        onClick = { courant = m; menu = false },
                                    )
                                }
                            }
                        },
                        label = { Text("Plus") },
                    )
                }
            }
        },
    ) { marges ->
        Column(Modifier.padding(marges).padding(horizontal = 16.dp).fillMaxSize()) {
            Avertissement.pour(connecte.me, modele.appareilSansVerrou).forEach { a ->
                BandeauAvertissement(a, ouvrirCompte = if (a == Avertissement.SESSION_COURTE && connecte.me.passkeyCount == 0L && Module.PROFIL in espace.modules) {
                    { courant = Module.PROFIL }
                } else {
                    null
                })
            }
            // Panne ou maintenance annoncée : le détail est dans « Aide ».
            modele.ouverture?.service?.let { b ->
                TextButton({ courant = Aide.MODULE }, Modifier.fillMaxWidth().testTag("bandeau-service")) {
                    Text(b.titre, color = if (b.panne) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurface)
                }
            }
            Ouverture.bandeau(courant.name, modele.ouverture)?.let {
                Text(it, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(vertical = 8.dp))
            }
            EcranModule(courant, modele, connecte, ouvrir = { courant = it })
        }
    }
}

/** Dans la barre du bas, la place manque : « Vie scolaire » s'affichait « Vie » et « Emploi du temps » « Emploi du ». */
internal fun libelleOnglet(titre: String): String = when (titre) {
    "Vie scolaire" -> "Vie sco"
    "Emploi du temps" -> "EDT"
    else -> titre
}
