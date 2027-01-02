package fr.scolia.mobile.app.ecrans

import androidx.compose.material3.OutlinedTextField
import fr.scolia.mobile.core.SeanceFamille
import fr.scolia.mobile.core.annoncerDepartPeriscolaire
import fr.scolia.mobile.core.DepartAnnonceBody
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Card
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.runtime.snapshots.SnapshotStateMap
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.PeriscolaireModules
import fr.scolia.mobile.core.AppelActivite
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.InscriptionActivite
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.LigneTransport
import fr.scolia.mobile.core.Periscolaire
import fr.scolia.mobile.core.PeriscolaireFamille
import fr.scolia.mobile.core.AbsenceFamilleBody
import fr.scolia.mobile.core.annoncerAbsencePeriscolaire
import fr.scolia.mobile.core.PeriscolaireRemise
import fr.scolia.mobile.core.PerturbationsTransport
import fr.scolia.mobile.core.perturbationsTransport
import fr.scolia.mobile.core.RemiseBody
import fr.scolia.mobile.core.personnesHabilitees
import fr.scolia.mobile.core.remettreEleve
import fr.scolia.mobile.core.activitesFamille
import fr.scolia.mobile.core.calendrierPeriscolaire
import fr.scolia.mobile.core.etatTransports
import fr.scolia.mobile.core.libellePerturbation
import fr.scolia.mobile.core.demanderInscription
import fr.scolia.mobile.core.retirerInscriptionFamille
import fr.scolia.mobile.core.accepterPlaceFamille
import fr.scolia.mobile.core.activitesPeriscolaires
import fr.scolia.mobile.core.appelActivite
import fr.scolia.mobile.core.faireAppelActivite
import fr.scolia.mobile.core.attendusSeance
import fr.scolia.mobile.core.lignesTransport
import fr.scolia.mobile.core.monteesTransport
import fr.scolia.mobile.core.seancesActivite
import kotlinx.coroutines.launch
import java.time.LocalDate

private fun <T> direct(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

/** Déclarations d'écran des modules du périscolaire (une ligne chacune dans [RegistreEcrans]). */
val ecranPeriscolaire = EcranDeclare(PeriscolaireModules.ACTIVITES) { m, _, _ -> EcranPeriscolaire(m) }
val ecranTransport = EcranDeclare(PeriscolaireModules.TRANSPORT) { m, _, _ -> EcranTransport(m) }
val ecranActivitesEnfant = EcranDeclare(PeriscolaireModules.ACTIVITES_ENFANT) { m, _, _ -> EcranActivitesEnfant(m) }

/**
 * Périscolaire (socle 43, lot P0) : l'appel d'une séance d'activité (club, étude, garderie). Créer une activité,
 * inscrire et facturer restent sur le web (D-003) ; le serveur valide l'appel (inscrits seulement, séance non annulée).
 */
@Composable
fun EcranPeriscolaire(modele: AppModele) {
    val client = modele.client!!
    var activiteId by rememberSaveable { mutableStateOf<String?>(null) }
    var seanceId by rememberSaveable { mutableStateOf<String?>(null) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Activités")
        val aid = activiteId
        val sid = seanceId
        if (aid == null) {
            Chargeur("activites", modele::sessionPerdue, { direct(client.activitesPeriscolaires()) }) { liste, _ ->
                val l = Periscolaire.activitesAppelables(liste)
                if (l.isEmpty()) Text("Aucune activité ouverte pour le moment.")
                l.forEach { a ->
                    Card(Modifier.fillMaxWidth().heightIn(min = 72.dp).clickable(role = Role.Button) { activiteId = a.id }.testTag("activite-${a.id}")) {
                        Column(Modifier.padding(16.dp)) {
                            Text(a.libelle, style = MaterialTheme.typography.titleMedium)
                            Text(Periscolaire.phraseHoraire(a))
                            Text(Periscolaire.phraseEffectif(a), color = MaterialTheme.colorScheme.onSurfaceVariant)
                        }
                    }
                }
            }
        } else if (sid == null) {
            TextButton(onClick = { activiteId = null }, modifier = Modifier.heightIn(min = 48.dp)) { Text("‹ Toutes les activités") }
            Chargeur(aid, modele::sessionPerdue, { direct(client.seancesActivite(aid)) }) { seances, _ ->
                val l = Periscolaire.seancesAAppeler(seances, LocalDate.now().toString())
                if (l.isEmpty()) Text("Aucune séance à appeler. Les séances se préparent sur le web.")
                l.forEach { s ->
                    Ligne(dateFr(s.jour), Periscolaire.libelleEtatSeance(s), modifier = Modifier.clickable(role = Role.Button) { seanceId = s.id }.testTag("seance-${s.id}"))
                    HorizontalDivider()
                }
            }
        } else {
            TextButton(onClick = { seanceId = null }, modifier = Modifier.heightIn(min = 48.dp)) { Text("‹ Séances") }
            Chargeur(sid, modele::sessionPerdue, {
                val appel = client.appelActivite(sid)
                direct(appel to client.attendusSeance(sid))
            }) { (appel, inscrits), _ -> FeuilleAppel(modele, sid, appel, inscrits) }
        }
    }
}

@Composable
private fun FeuilleAppel(modele: AppModele, seanceId: String, appel: AppelActivite, inscrits: List<InscriptionActivite>) {
    val client = modele.client!!
    val appeles = remember(inscrits) { Periscolaire.inscritsAppeles(inscrits) }
    val statuts: SnapshotStateMap<String, String> = remember(appel, inscrits) {
        mutableStateMapOf<String, String>().also { it.putAll(Periscolaire.statutsInitiaux(inscrits, appel)) }
    }
    var envoi by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var fait by remember { mutableStateOf<String?>(null) }
    var version by remember { mutableIntStateOf(0) }
    val portee = rememberCoroutineScope()
    if (appeles.isEmpty()) {
        Text("Aucun élève n'est attendu à cette séance.")
        return
    }
    Text("Séance du ${dateFr(appel.seance.jour)}", style = MaterialTheme.typography.titleMedium)
    appeles.forEach { e ->
        Column(Modifier.padding(vertical = 4.dp)) {
            Text(e.eleveLibelle.ifBlank { "Élève" }, style = MaterialTheme.typography.bodyLarge)
            e.annonce?.let { Text(it, color = MaterialTheme.colorScheme.error) }
            RemiseEnfant(modele, seanceId, e.eleveId)
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                Periscolaire.STATUTS.forEach { st ->
                    FilterChip(
                        selected = statuts[e.eleveId] == st,
                        onClick = { statuts[e.eleveId] = st },
                        label = { Text(Periscolaire.libelleStatut(st)) },
                        modifier = Modifier.heightIn(min = 48.dp).semantics { role = Role.RadioButton },
                    )
                }
            }
        }
        HorizontalDivider()
    }
    Text(Periscolaire.resume(statuts.toMap()), Modifier.semantics { liveRegion = LiveRegionMode.Polite })
    fait?.let { Text(it, Modifier.semantics { liveRegion = LiveRegionMode.Polite }.testTag("appel-fait")) }
    MessageErreur(erreur)
    Button(
        enabled = !envoi,
        modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("appel-enregistrer"),
        onClick = {
            envoi = true
            val corps = Periscolaire.corpsAppel(statuts.toMap())
            portee.launch {
                erreur = null
                fait = null
                try {
                    modele.cles.executer(Periscolaire.intention(seanceId, corps)) { k -> client.faireAppelActivite(seanceId, corps, k) }
                    fait = "Appel enregistré."
                    version++
                } catch (e: ErreurApi.NonAuthentifie) {
                    modele.sessionPerdue()
                } catch (e: ErreurApi.AppliTropAncienne) {
                    MiseAJour.exiger(e.message)
                } catch (e: kotlinx.coroutines.CancellationException) {
                    throw e
                } catch (e: ErreurApi.HorsLigne) {
                    erreur = "La connexion a échoué : renvoyez l'appel sans le modifier, il ne sera pas enregistré deux fois."
                } catch (e: Exception) {
                    erreur = e.message
                } finally {
                    envoi = false
                }
            }
        },
    ) { Text("Enregistrer l'appel") }
}

/** Transports (socle 43, lot T0) : qui monte à quel arrêt, un jour donné (le conducteur, la vie scolaire). */
@Composable
fun EcranTransport(modele: AppModele) {
    val client = modele.client!!
    var ligneId by rememberSaveable { mutableStateOf<String?>(null) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Qui monte")
        Chargeur("perturbations", modele::sessionPerdue, { direct(client.perturbationsTransport()) }) { l, _ ->
            if (l.isNotEmpty()) {
                Text("Perturbations du jour", style = MaterialTheme.typography.titleMedium)
                l.forEach { Text(PerturbationsTransport.libelle(it), Modifier.semantics { liveRegion = LiveRegionMode.Polite }) }
            }
        }
        Chargeur("lignes", modele::sessionPerdue, { direct(client.lignesTransport()) }) { lignes, _ ->
            if (lignes.isEmpty()) {
                Text("Aucune ligne de transport n'est créée.")
                return@Chargeur
            }
            val choisie = lignes.firstOrNull { it.id == ligneId } ?: lignes.first()
            if (lignes.size > 1) {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    lignes.forEach { l ->
                        FilterChip(
                            selected = l.id == choisie.id,
                            onClick = { ligneId = l.id },
                            label = { Text(l.libelle) },
                            modifier = Modifier.heightIn(min = 48.dp),
                        )
                    }
                }
            }
            Montees(modele, choisie)
        }
    }
}

@Composable
private fun Montees(modele: AppModele, ligne: LigneTransport) {
    val client = modele.client!!
    var decalage by rememberSaveable { mutableIntStateOf(0) }
    val jour = LocalDate.now().plusDays(decalage.toLong())
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        TextButton(onClick = { decalage-- }, modifier = Modifier.heightIn(min = 48.dp)) { Text("‹ Veille") }
        Text(dateFr(jour.toString()), Modifier.padding(top = 12.dp), style = MaterialTheme.typography.titleMedium)
        TextButton(onClick = { decalage++ }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Lendemain ›") }
    }
    Chargeur(ligne.id to jour, modele::sessionPerdue, { direct(client.monteesTransport(ligne.id, jour.toString())) }) { montees, _ ->
        if (montees.isEmpty()) Text("Personne ne monte ce jour-là.")
        else Text("${montees.size} élève${if (montees.size > 1) "s" else ""}", Modifier.semantics { liveRegion = LiveRegionMode.Polite })
        Periscolaire.parArret(montees, ligne).forEach { (arret, l) ->
            val h = Periscolaire.heureCourte(arret.heureMatin)
            Text(arret.libelle + if (h.isNotEmpty()) " · $h" else "", style = MaterialTheme.typography.titleMedium)
            l.forEach { m ->
                Ligne(m.eleveLibelle.ifBlank { "Élève" }, "Descend à ${Periscolaire.trajet(m, ligne).substringAfter("→ ")}")
                HorizontalDivider()
            }
        }
    }
}

/**
 * Activités de l'enfant (socle 43, lot P1) : la famille inscrit ou retire son enfant (la demande vaut autorisation) et
 * voit les prochaines séances, annulées comprises. Le serveur décide (places, liste d'attente, autorité parentale).
 */
@Composable
fun EcranActivitesEnfant(modele: AppModele) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var info by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Activités de l'enfant")
        info?.let { Text(it, Modifier.semantics { liveRegion = LiveRegionMode.Polite }) }
        MessageErreur(erreur)
        // Réservé aux parents : en cas de refus ou de panne, la section ne s'affiche pas.
        Chargeur(version, modele::sessionPerdue, { direct(runCatching { client.etatTransports() }.getOrNull().orEmpty()) }) { cars, _ ->
            cars.forEach { Text("Transports aujourd'hui : ${it.ligneLibelle}, ${libellePerturbation(it)}.") }
        }
        Chargeur(version, modele::sessionPerdue, { direct(client.activitesFamille() to client.calendrierPeriscolaire()) }) { (activites, seances), _ ->
            if (activites.isEmpty()) Text("Aucune activité n'est ouverte pour vos enfants.")
            activites.forEach { a ->
                Card(Modifier.fillMaxWidth()) {
                    Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        Text(a.activite.libelle, style = MaterialTheme.typography.titleMedium)
                        Text(a.eleveLibelle.ifBlank { "Élève" })
                        Text(Periscolaire.phraseHoraire(a.activite))
                        Text(PeriscolaireFamille.libelleEtat(a.inscriptionEtat), color = MaterialTheme.colorScheme.onSurfaceVariant)
                        val actif = PeriscolaireFamille.inscrit(a)
                        val propose = a.inscriptionEtat == "proposee"
                        val inscription = a.inscriptionId
                        if (propose && inscription != null) {
                            Button(
                                modifier = Modifier.heightIn(min = 48.dp).testTag("accepter-$inscription"),
                                onClick = {
                                    portee.launch {
                                        erreur = null
                                        try {
                                            modele.cles.executer("per-accepter:$inscription") { k -> client.accepterPlaceFamille(inscription, k) }
                                            info = "La place est prise."
                                            version++
                                        } catch (e: ErreurApi.NonAuthentifie) {
                                            modele.sessionPerdue()
                                        } catch (e: ErreurApi.AppliTropAncienne) {
                                            MiseAJour.exiger(e.message)
                                        } catch (e: kotlinx.coroutines.CancellationException) {
                                            throw e
                                        } catch (e: Exception) {
                                            erreur = e.message
                                        }
                                    }
                                },
                            ) { Text("Prendre la place") }
                        }
                        Button(
                            modifier = Modifier.heightIn(min = 48.dp).testTag("activite-${a.activite.id}-${a.eleveId}"),
                            onClick = {
                                portee.launch {
                                    erreur = null
                                    try {
                                        if (actif) {
                                            val id = a.inscriptionId ?: return@launch
                                            modele.cles.executer("per-retrait:$id") { k -> client.retirerInscriptionFamille(id, k) }
                                            info = "Inscription retirée."
                                        } else {
                                            val i = modele.cles.executer(PeriscolaireFamille.intentionInscription(a.activite.id, a.eleveId)) { k ->
                                                client.demanderInscription(a.activite.id, a.eleveId, k)
                                            }
                                            info = if (i.etat == "attente") "L'activité est complète : liste d'attente." else "Inscription enregistrée."
                                        }
                                        version++
                                    } catch (e: ErreurApi.NonAuthentifie) {
                                        modele.sessionPerdue()
                                    } catch (e: ErreurApi.AppliTropAncienne) {
                                        MiseAJour.exiger(e.message)
                                    } catch (e: kotlinx.coroutines.CancellationException) {
                                        throw e
                                    } catch (e: Exception) {
                                        erreur = e.message
                                    }
                                }
                            },
                        ) { Text(if (propose) "Refuser la place" else if (actif) "Retirer l'inscription" else "Inscrire mon enfant") }
                    }
                }
            }
            Text("Prochaines séances", style = MaterialTheme.typography.titleMedium)
            if (seances.isEmpty()) Text("Aucune séance prévue dans les 30 prochains jours.")
            seances.forEach { s ->
                Ligne(dateFr(s.jour), PeriscolaireFamille.libelleSeance(s), if (s.absentAnnonce) "Absence annoncée" else s.departAnnonce?.let { "Départ annoncé à ${it.take(5)}" } ?: "")
                if (s.etat != "annulee" && s.seanceId.isNotBlank()) {
                    OutlinedButton(
                        modifier = Modifier.heightIn(min = 48.dp).testTag("absence-${s.seanceId}-${s.eleveId}"),
                        onClick = {
                            portee.launch {
                                erreur = null
                                try {
                                    val corps = AbsenceFamilleBody(s.eleveId, !s.absentAnnonce)
                                    modele.cles.executer("per-absence:${s.seanceId}:${s.eleveId}:${corps.absent}") { k -> client.annoncerAbsencePeriscolaire(s.seanceId, corps, k) }
                                    info = if (corps.absent) "L'établissement est prévenu." else "Absence retirée."
                                    version++
                                } catch (e: ErreurApi.NonAuthentifie) {
                                    modele.sessionPerdue()
                                } catch (e: ErreurApi.AppliTropAncienne) {
                                    MiseAJour.exiger(e.message)
                                } catch (e: kotlinx.coroutines.CancellationException) {
                                    throw e
                                } catch (e: Exception) {
                                    erreur = e.message
                                }
                            }
                        },
                    ) { Text(if (s.absentAnnonce) "Finalement, viendra" else "Ne viendra pas") }
                    DepartAnticipe(modele, s) { message ->
                        info = message
                        version++
                    }
                }
                HorizontalDivider()
            }
        }
    }
}

/** Départ anticipé annoncé : l'enfant reste attendu jusqu'à son départ, les encadrants voient l'annonce. */
@Composable
private fun DepartAnticipe(modele: AppModele, s: SeanceFamille, fait: (String) -> Unit) {
    val client = modele.client!!
    var ouvert by remember { mutableStateOf(false) }
    var heure by remember { mutableStateOf("") }
    var avec by remember { mutableStateOf("") }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    fun envoyer(corps: DepartAnnonceBody, message: String) {
        portee.launch {
            erreur = null
            try {
                modele.cles.executer("per-depart:${s.seanceId}:${s.eleveId}:${corps.heure}:${corps.retirer}") { k ->
                    client.annoncerDepartPeriscolaire(s.seanceId, corps, k)
                }
                ouvert = false
                fait(message)
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                erreur = e.message
            }
        }
    }
    TextButton(onClick = { ouvert = !ouvert }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Partira plus tôt") }
    MessageErreur(erreur)
    if (ouvert) {
        OutlinedTextField(heure, { heure = it }, label = { Text("Heure du départ (16:30)") }, singleLine = true)
        OutlinedTextField(avec, { avec = it }, label = { Text("Qui vient (facultatif)") }, singleLine = true)
        Button(
            modifier = Modifier.heightIn(min = 48.dp),
            enabled = Regex("([01]?\\d|2[0-3]):[0-5]\\d").matches(heure.trim()),
            onClick = {
                val h = heure.trim().padStart(5, '0') + ":00"
                envoyer(DepartAnnonceBody(s.eleveId, h, avec.trim().ifBlank { null }), "Départ annoncé. L'enfant reste attendu jusqu'à son départ.")
            },
        ) { Text("Annoncer le départ") }
        if (s.departAnnonce != null) {
            TextButton(onClick = { envoyer(DepartAnnonceBody(s.eleveId, retirer = true), "Annonce de départ retirée.") }) { Text("Retirer l'annonce") }
        }
    }
}

/** Remise en fin d'activité : seules les personnes habilitées aujourd'hui sont proposées (le serveur contrôle et refuse le reste). */
@Composable
private fun RemiseEnfant(modele: AppModele, seanceId: String, eleveId: String) {
    val client = modele.client!!
    var ouverte by remember { mutableStateOf(false) }
    var info by remember { mutableStateOf<String?>(null) }
    var erreur by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()
    TextButton(onClick = { ouverte = !ouverte }, modifier = Modifier.heightIn(min = 48.dp)) { Text(if (ouverte) "Masquer la remise" else "Remise de l'enfant") }
    info?.let { Text(it, Modifier.semantics { liveRegion = LiveRegionMode.Polite }) }
    MessageErreur(erreur)
    if (ouverte) {
        Chargeur("remise-$seanceId-$eleveId", modele::sessionPerdue, { direct(client.personnesHabilitees(seanceId, eleveId)) }) { l, _ ->
            if (l.isEmpty()) Text(PeriscolaireRemise.AUCUNE)
            l.forEach { p ->
                Button(
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp),
                    onClick = {
                        val corps = RemiseBody(eleveId, p.personneId)
                        portee.launch {
                            erreur = null
                            try {
                                modele.cles.executer(PeriscolaireRemise.intention(seanceId, corps)) { k -> client.remettreEleve(seanceId, corps, k) }
                                info = "Remise enregistrée."
                                ouverte = false
                            } catch (e: ErreurApi.NonAuthentifie) {
                                modele.sessionPerdue()
                            } catch (e: ErreurApi.AppliTropAncienne) {
                                MiseAJour.exiger(e.message)
                            } catch (e: kotlinx.coroutines.CancellationException) {
                                throw e
                            } catch (e: Exception) {
                                erreur = e.message
                            }
                        }
                    },
                ) { Text("Remettre à " + PeriscolaireRemise.libelle(p)) }
            }
        }
    }
}
