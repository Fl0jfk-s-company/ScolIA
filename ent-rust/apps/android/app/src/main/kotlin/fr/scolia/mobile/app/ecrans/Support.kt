package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.ActiviteCourante
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.BuildConfig
import fr.scolia.mobile.app.securite.PasskeyAndroid
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.AutorisationSupport
import fr.scolia.mobile.core.DeciderAutorisationSupport
import fr.scolia.mobile.core.DemandeSupport
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.OuvrirDemandeSupport
import fr.scolia.mobile.core.ParlerQuelquun
import fr.scolia.mobile.core.Support
import fr.scolia.mobile.core.changerDemandeSupport
import fr.scolia.mobile.core.confirmerParPasskey
import fr.scolia.mobile.core.couperAutorisationSupport
import fr.scolia.mobile.core.deciderAutorisationSupport
import fr.scolia.mobile.core.ecrireDemandeSupport
import fr.scolia.mobile.core.ouvrirDemandeSupport
import fr.scolia.mobile.core.support

/** Écran « Support ScolIA » (une ligne dans [RegistreEcrans]). */
val ecranSupport = EcranDeclare(Support.MODULE) { m, c, _ -> EcranSupport(m, passkey = c.me.passkeyCount > 0) }

/** Accorder ou couper l'accès de l'équipe, suivre ses demandes, en ouvrir une. */
@Composable
fun EcranSupport(modele: AppModele, passkey: Boolean) {
    var message by remember { mutableStateOf<String?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    val agir: (String, suspend () -> Unit) -> Unit = { ok, bloc -> message = null; geste(modele, portee, { envoi = it }, { erreur = it }) { bloc(); message = ok } }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(Support.PROMESSE, style = MaterialTheme.typography.bodyMedium)
        MessageErreur(erreur)
        message?.let { Text(it, Modifier.testTag("support-succes")) }
        Chargeur("support", modele::sessionPerdue, { Lecture(modele.client!!.support(), false, System.currentTimeMillis()) }) { v, recharger ->
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                if (v.autorisations.isNotEmpty()) {
                    Titre("Accès de l'équipe")
                    Support.trier(v.autorisations).take(20).forEach { a -> Autorisation(modele, a, v.peutAutoriser, passkey, envoi, agir, recharger) }
                }
                v.urgences.forEach { u -> Text("Accès d'urgence le ${ParlerQuelquun.dateHeure(u.le)}, par ${u.intervenant} : ${u.motif}") }
                Titre("Demandes")
                if (v.demandes.isEmpty()) Text("Aucune demande.", Modifier.testTag("support-vide"))
                v.demandes.forEach { d -> Demande(modele, d, envoi, agir, recharger) }
                HorizontalDivider()
                Ouvrir(modele, envoi, agir, recharger)
            }
        }
    }
}

@Composable
private fun Autorisation(
    modele: AppModele,
    a: AutorisationSupport,
    peut: Boolean,
    passkey: Boolean,
    envoi: Boolean,
    agir: (String, suspend () -> Unit) -> Unit,
    recharger: () -> Unit,
) {
    var mdp by remember(a.id) { mutableStateOf("") }
    val accorder: (suspend () -> String) -> Unit = { preuve ->
        agir(Support.ACCORDE) {
            modele.client!!.deciderAutorisationSupport(a.id, DeciderAutorisationSupport(true, preuve()))
            recharger()
        }
    }
    Card(Modifier.fillMaxWidth().testTag("autorisation-${a.id}")) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text("${a.intervenant} (équipe ScolIA)", style = MaterialTheme.typography.titleMedium)
            Text(Support.etatAutorisation(a))
            Text("Demande n° ${a.demandeNumero} : ${a.demandeObjet}", style = MaterialTheme.typography.bodySmall)
            Text("Pourquoi : ${a.motif}")
            Support.portee(a).forEach { Text(it, style = MaterialTheme.typography.bodyMedium) }
            Support.rapport(a).forEach { Text(it, style = MaterialTheme.typography.bodySmall) }
            if (peut && a.etat == "demandee") {
                if (passkey) {
                    Button(
                        { accorder { modele.client!!.confirmerParPasskey(PasskeyAndroid(ActiviteCourante::exiger), BuildConfig.DOMAINE_SCOLIA) } },
                        Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("support-accorder-passkey"), enabled = !envoi,
                    ) { Text("Accorder avec ma passkey") }
                }
                OutlinedTextField(
                    mdp, { mdp = it }, label = { Text(if (passkey) "Ou mon mot de passe" else "Mon mot de passe") }, singleLine = true,
                    visualTransformation = PasswordVisualTransformation(), keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
                    modifier = Modifier.fillMaxWidth().testTag("support-mdp"),
                )
                Button(
                    { val saisi = mdp; mdp = ""; accorder { saisi } },
                    Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("support-accorder"), enabled = !envoi && mdp.isNotEmpty(),
                ) { Text("Accorder l'accès") }
                OutlinedButton(
                    { agir(Support.REFUSE) { modele.client!!.deciderAutorisationSupport(a.id, DeciderAutorisationSupport(false)); recharger() } },
                    Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("support-refuser"), enabled = !envoi,
                ) { Text("Refuser") }
            }
            if (peut && a.etat == "accordee") {
                Button(
                    { agir(Support.COUPE) { modele.client!!.couperAutorisationSupport(a.id); recharger() } },
                    Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("support-couper"), enabled = !envoi,
                ) { Text("Couper l'accès maintenant") }
            }
        }
    }
}

@Composable
private fun Demande(modele: AppModele, d: DemandeSupport, envoi: Boolean, agir: (String, suspend () -> Unit) -> Unit, recharger: () -> Unit) {
    var ouverte by remember(d.id) { mutableStateOf(d.etat == "attente") }
    var texte by remember(d.id) { mutableStateOf("") }
    Card(Modifier.fillMaxWidth().testTag("demande-${d.numero}")) {
        Column(Modifier.padding(horizontal = 16.dp, vertical = 8.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            TextButton({ ouverte = !ouverte }, Modifier.fillMaxWidth().heightIn(min = 48.dp)) {
                Text("n° ${d.numero} : ${d.objet}", Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
            }
            Text(Support.etat(d.etat) + (d.prisePar?.let { " · $it" } ?: "") + if (d.enRetard) " · réponse en retard" else "", style = MaterialTheme.typography.bodySmall)
            if (ouverte) {
                d.messages.forEach { m ->
                    Text("${m.auteur}${if (m.editeur) " (équipe ScolIA)" else ""}, ${ParlerQuelquun.dateHeure(m.le)}", style = MaterialTheme.typography.labelMedium)
                    Text(m.texte)
                }
                if (Support.ouverte(d)) {
                    OutlinedTextField(texte, { texte = it.take(Support.TEXTE_MAX) }, label = { Text("Répondre") }, modifier = Modifier.fillMaxWidth())
                    Button(
                        {
                            val t = texte.trim()
                            agir("Message envoyé.") {
                                modele.cles.executer("support-ecrire:${d.id}:${d.messages.size}:$t") { k -> modele.client!!.ecrireDemandeSupport(d.id, t, k) }
                                texte = ""
                                recharger()
                            }
                        },
                        Modifier.heightIn(min = 48.dp), enabled = !envoi && texte.isNotBlank(),
                    ) { Text("Envoyer") }
                    TextButton({ agir("Demande close.") { modele.client!!.changerDemandeSupport(d.id, "close"); recharger() } }, Modifier.heightIn(min = 48.dp), enabled = !envoi) { Text("C'est réglé, clore") }
                } else {
                    TextButton({ agir("Demande rouverte.") { modele.client!!.changerDemandeSupport(d.id, "ouverte"); recharger() } }, Modifier.heightIn(min = 48.dp), enabled = !envoi) { Text("Rouvrir") }
                }
            }
        }
    }
}

@Composable
private fun Ouvrir(modele: AppModele, envoi: Boolean, agir: (String, suspend () -> Unit) -> Unit, recharger: () -> Unit) {
    var categorie by remember { mutableStateOf("panne") }
    var gravite by remember { mutableStateOf("genant") }
    var objet by remember { mutableStateOf("") }
    var texte by remember { mutableStateOf("") }
    Titre("Nouvelle demande")
    Text(Support.SANS_NOM, style = MaterialTheme.typography.bodySmall)
    Support.CATEGORIES.forEach { (c, nom) -> FilterChip(categorie == c, { categorie = c }, { Text(nom) }, Modifier.heightIn(min = 48.dp)) }
    HorizontalDivider()
    Support.GRAVITES.forEach { (g, nom) -> FilterChip(gravite == g, { gravite = g }, { Text(nom) }, Modifier.heightIn(min = 48.dp)) }
    OutlinedTextField(objet, { objet = it.take(Support.OBJET_MAX) }, label = { Text("En quelques mots") }, singleLine = true, modifier = Modifier.fillMaxWidth().testTag("support-objet"))
    OutlinedTextField(texte, { texte = it.take(Support.TEXTE_MAX) }, label = { Text("Ce qui se passe") }, modifier = Modifier.fillMaxWidth().testTag("support-texte"))
    Button(
        {
            val corps = OuvrirDemandeSupport(categorie, gravite, objet.trim(), texte.trim())
            agir("Demande envoyée à l'équipe ScolIA.") {
                modele.cles.executer("support-ouvrir:$corps") { k -> modele.client!!.ouvrirDemandeSupport(corps, k) }
                objet = ""
                texte = ""
                recharger()
            }
        },
        Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("support-ouvrir"), enabled = !envoi && Support.valide(objet, texte),
    ) { Text("Envoyer la demande") }
}
