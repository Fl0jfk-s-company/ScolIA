package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.ArriveeVisiteurBody
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.VisiteAccueil
import fr.scolia.mobile.core.Visiteurs
import fr.scolia.mobile.core.enregistrerArrivee
import fr.scolia.mobile.core.enregistrerDepart
import fr.scolia.mobile.core.visiteursPresents
import kotlinx.coroutines.launch

/** Déclaration de l'écran du module « Visiteurs » (une ligne dans [RegistreEcrans]). */
val ecranVisiteurs = EcranDeclare(Visiteurs.MODULE) { m, _, _ -> EcranVisiteurs(m) }

/**
 * Accueil, registre des visiteurs (socle 14, lot AC7) : qui est dans l'établissement, enregistrer une arrivée en
 * quelques gestes, noter un départ. Relecture du registre, export et remise d'un élève restent sur le web (D-003).
 * Ce sont des noms d'adultes : lecture directe, aucune copie sur l'appareil. Écriture après confirmation.
 */
@Composable
fun EcranVisiteurs(modele: AppModele) {
    val client = modele.client!!
    var formulaire by remember { mutableStateOf(false) }
    var version by remember { mutableIntStateOf(0) }
    var depart by remember { mutableStateOf<VisiteAccueil?>(null) }
    var envoiDepart by remember { mutableStateOf(false) }
    var erreurDepart by remember { mutableStateOf<String?>(null) }
    var info by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()

    if (formulaire) {
        FormulaireArrivee(
            modele,
            annuler = { formulaire = false },
            fait = { v ->
                formulaire = false
                info = "Arrivée enregistrée : ${Visiteurs.identite(v)}, ${Visiteurs.heure(v.arriveeLe)}."
                version++
            },
        )
        return
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Visiteurs")
        info?.let {
            Card(Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite }.testTag("visiteurs-info")) {
                Text(it, Modifier.padding(16.dp))
            }
        }
        Button(
            onClick = { info = null; erreurDepart = null; formulaire = true },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("visiteurs-arrivee"),
        ) { Text("Enregistrer une arrivée") }
        MessageErreur(erreurDepart)
        Chargeur(version, modele::sessionPerdue, { Lecture(client.visiteursPresents(), false, System.currentTimeMillis()) }) { p, recharger ->
            Text(
                if (p.personnes == 0) "Aucun visiteur dans l'établissement." else "Dans l'établissement : ${p.personnes} personne${if (p.personnes > 1) "s" else ""}.",
                style = MaterialTheme.typography.titleMedium,
                modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite }.testTag("visiteurs-total"),
            )
            p.visites.forEach { v ->
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Column(Modifier.weight(1f)) {
                        Ligne(Visiteurs.identite(v), "${Visiteurs.detail(v)} · arrivé à ${Visiteurs.heure(v.arriveeLe)}")
                    }
                    OutlinedButton(
                        onClick = { erreurDepart = null; depart = v },
                        modifier = Modifier.heightIn(min = 48.dp).testTag("visiteurs-depart-${v.id}"),
                    ) { Text("Départ") }
                }
                HorizontalDivider()
            }
            if (p.departNonEnregistre.isNotEmpty()) {
                Titre("Départ non enregistré")
                Text("Ces visites sont ouvertes depuis plus de 18 h : elles ne sont plus comptées sur site. L'heure réelle de départ se régularise sur le web.")
                p.departNonEnregistre.forEach { v ->
                    Ligne(Visiteurs.identite(v), "${Visiteurs.detail(v)} · arrivé à ${Visiteurs.heure(v.arriveeLe)}")
                    HorizontalDivider()
                }
            }
            TextButton(onClick = recharger, modifier = Modifier.heightIn(min = 48.dp)) { Text("Actualiser") }
        }
    }

    depart?.let { v ->
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoiDepart) depart = null },
            title = { Text("Noter le départ ?") },
            text = { Text("${Visiteurs.identite(v)} quitte l'établissement maintenant. L'heure est celle du serveur et ne se modifie pas ici.") },
            confirmButton = {
                TextButton(
                    enabled = !envoiDepart,
                    modifier = Modifier.testTag("visiteurs-depart-confirmer"),
                    onClick = {
                        envoiDepart = true
                        portee.launch {
                            erreurDepart = null
                            try {
                                modele.cles.executer(Visiteurs.intentionDepart(v.id)) { k -> client.enregistrerDepart(v.id, k) }
                                info = "Départ enregistré : ${Visiteurs.identite(v)}."
                                version++
                            } catch (e: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (e: ErreurApi.AppliTropAncienne) {
                                MiseAJour.exiger(e.message)
                            } catch (e: kotlinx.coroutines.CancellationException) {
                                throw e
                            } catch (e: ErreurApi.HorsLigne) {
                                erreurDepart = "La connexion a échoué : le départ n'est peut-être pas noté. Actualisez la liste avant de recommencer."
                            } catch (e: Exception) {
                                erreurDepart = e.message
                                version++
                            } finally {
                                envoiDepart = false
                                depart = null
                            }
                        }
                    },
                ) { Text("Noter le départ") }
            },
            dismissButton = { TextButton(enabled = !envoiDepart, onClick = { depart = null }) { Text("Annuler") } },
        )
    }
}

@Composable
private fun FormulaireArrivee(modele: AppModele, annuler: () -> Unit, fait: (VisiteAccueil) -> Unit) {
    val client = modele.client!!
    // Noms d'adultes : en mémoire seulement (jamais dans l'état d'instance sauvegardé).
    var nom by remember { mutableStateOf("") }
    var prenom by remember { mutableStateOf("") }
    var organisme by remember { mutableStateOf("") }
    var motif by rememberSaveable { mutableStateOf("rendez_vous") }
    var service by remember { mutableStateOf("") }
    var badge by remember { mutableStateOf("") }
    var pieceVue by rememberSaveable { mutableStateOf(false) }
    var accompagnants by rememberSaveable { mutableStateOf("") }
    var tente by remember { mutableStateOf(false) }
    var confirmer by remember { mutableStateOf(false) }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()

    val erreurs = listOfNotNull(
        Visiteurs.erreurNom(nom), Visiteurs.erreurPrenom(prenom), Visiteurs.erreurOrganisme(organisme),
        Visiteurs.erreurService(service), Visiteurs.erreurBadge(badge), Visiteurs.erreurAccompagnants(accompagnants),
    )

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Arrivée d'un visiteur")
        Text("L'heure d'arrivée est celle du serveur. Ne notez jamais de numéro de pièce d'identité : indiquez seulement qu'elle a été vue.")
        OutlinedTextField(
            nom, { nom = it.take(Visiteurs.NOM_MAX + 20) },
            label = { Text("Nom") },
            isError = tente && Visiteurs.erreurNom(nom) != null,
            supportingText = { if (tente) Visiteurs.erreurNom(nom)?.let { Text(it) } },
            singleLine = true,
            modifier = Modifier.fillMaxWidth().testTag("visiteurs-nom"),
        )
        OutlinedTextField(
            prenom, { prenom = it.take(Visiteurs.NOM_MAX + 20) },
            label = { Text("Prénom") },
            isError = tente && Visiteurs.erreurPrenom(prenom) != null,
            supportingText = { if (tente) Visiteurs.erreurPrenom(prenom)?.let { Text(it) } },
            singleLine = true,
            modifier = Modifier.fillMaxWidth().testTag("visiteurs-prenom"),
        )
        OutlinedTextField(
            organisme, { organisme = it.take(Visiteurs.ORGANISME_MAX + 20) },
            label = { Text("Organisme (facultatif)") },
            isError = tente && Visiteurs.erreurOrganisme(organisme) != null,
            supportingText = { if (tente) Visiteurs.erreurOrganisme(organisme)?.let { Text(it) } },
            singleLine = true,
            modifier = Modifier.fillMaxWidth().testTag("visiteurs-organisme"),
        )
        Text("Motif de la visite", style = MaterialTheme.typography.titleSmall)
        Column(Modifier.selectableGroup()) {
            Visiteurs.MOTIFS.forEach { m ->
                Row(
                    Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(selected = m == motif, role = Role.RadioButton, onClick = { motif = m }),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    RadioButton(selected = m == motif, onClick = null)
                    Text(Visiteurs.libelleMotif(m), Modifier.padding(start = 8.dp))
                }
            }
        }
        OutlinedTextField(
            service, { service = it.take(Visiteurs.SERVICE_MAX + 20) },
            label = { Text("Personne ou service visité") },
            placeholder = { Text("Secrétariat, M. Rogue…") },
            isError = tente && Visiteurs.erreurService(service) != null,
            supportingText = { if (tente) Visiteurs.erreurService(service)?.let { Text(it) } },
            singleLine = true,
            modifier = Modifier.fillMaxWidth().testTag("visiteurs-service"),
        )
        OutlinedTextField(
            badge, { badge = it.take(Visiteurs.BADGE_MAX + 10) },
            label = { Text("Numéro de badge (facultatif)") },
            isError = tente && Visiteurs.erreurBadge(badge) != null,
            supportingText = { if (tente) Visiteurs.erreurBadge(badge)?.let { Text(it) } },
            singleLine = true,
            modifier = Modifier.fillMaxWidth().testTag("visiteurs-badge"),
        )
        OutlinedTextField(
            accompagnants, { accompagnants = it.take(3) },
            label = { Text("Accompagnants (facultatif)") },
            isError = tente && Visiteurs.erreurAccompagnants(accompagnants) != null,
            supportingText = { if (tente) Visiteurs.erreurAccompagnants(accompagnants)?.let { Text(it) } },
            singleLine = true,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
            modifier = Modifier.fillMaxWidth().testTag("visiteurs-accompagnants"),
        )
        Row(
            Modifier.fillMaxWidth().heightIn(min = 48.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text("Pièce d'identité vue", Modifier.weight(1f))
            Switch(pieceVue, { pieceVue = it }, modifier = Modifier.testTag("visiteurs-piece"))
        }
        MessageErreur(erreur)
        Button(
            onClick = { tente = true; if (erreurs.isEmpty()) confirmer = true },
            enabled = !envoi,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("visiteurs-enregistrer"),
        ) { Text("Enregistrer l'arrivée") }
        TextButton(onClick = annuler, enabled = !envoi, modifier = Modifier.heightIn(min = 48.dp)) { Text("Annuler") }
    }

    if (confirmer) {
        val corps: ArriveeVisiteurBody = Visiteurs.corps(nom, prenom, organisme, motif, service, badge, pieceVue, accompagnants)
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) confirmer = false },
            title = { Text("Enregistrer l'arrivée ?") },
            text = {
                Text(
                    "${corps.prenom} ${corps.nom} · ${Visiteurs.libelleMotif(corps.motif)} · pour ${corps.serviceVisite}" +
                        (if (corps.nbAccompagnants > 0) " · +${corps.nbAccompagnants}" else "") +
                        (if (corps.pieceVerifiee) " · pièce vue" else " · pièce non vue"),
                )
            },
            confirmButton = {
                TextButton(
                    enabled = !envoi,
                    modifier = Modifier.testTag("visiteurs-confirmer"),
                    onClick = {
                        envoi = true
                        portee.launch {
                            erreur = null
                            try {
                                val v = modele.cles.executer(Visiteurs.intention(corps)) { k -> client.enregistrerArrivee(corps, k) }
                                fait(v)
                            } catch (e: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (e: ErreurApi.AppliTropAncienne) {
                                MiseAJour.exiger(e.message)
                            } catch (e: kotlinx.coroutines.CancellationException) {
                                throw e
                            } catch (e: ErreurApi.HorsLigne) {
                                erreur = Visiteurs.MESSAGE_COUPURE
                            } catch (e: Exception) {
                                erreur = e.message
                            } finally {
                                envoi = false
                                confirmer = false
                            }
                        }
                    },
                ) { Text("Enregistrer") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { confirmer = false }) { Text("Annuler") } },
        )
    }
}
