package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** « Qui a consulté le dossier » (famille, élève) et la violation ouverte avec son horloge (direction). */
class ConsultationsViolationsTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    @Test
    fun consultations_decodage_et_phrases() = runTest {
        val corps = """{"depuis":"2025-09-01","dossiers":[{"sujet_type":"eleve","sujet_id":"e1","libelle":"Léa","total":1,"jours":[
          {"jour":"2026-11-03","lignes":[{"le":"2026-11-03T09:05:00Z","fonction":"Enseignant","service":"Enseignement","nature":"Consultation","section":"Scolarité","motif":"Urgence","mention":null}]}]}]}"""
        val c = client(FauxServeur(mapOf("GET /acces/consultations" to ReponseHttp(200, corps)))).consultationsDossier()
        val d = c.dossiers.single()
        val l = d.jours.single().lignes.single()
        assertEquals("Dossier de Léa", ConsultationsDossier.titre(d))
        assertEquals("1 consultation sur la période.", ConsultationsDossier.synthese(d.total))
        assertEquals("Enseignant · Enseignement", ConsultationsDossier.qui(l))
        assertEquals("Consultation · Scolarité — motif : Urgence", ConsultationsDossier.quoi(l))
        assertEquals("10:05", ConsultationsDossier.heure(l.le))
        assertEquals("Support", ConsultationsDossier.qui(l.copy(mention = "Support")))
        assertEquals("Personnel de l'établissement", ConsultationsDossier.qui(l.copy(fonction = "", service = "")))
    }

    @Test
    fun violations_ouvertes_triees_avec_horloge() = runTest {
        val corps = """[
          {"id":"a","reference":"VIO-1","intitule":"Clé perdue","connue_le":"2027-01-10T08:00:00Z","echeance_cnil_le":"2027-01-13T08:00:00Z","heures_restantes":10,"en_retard":false,"risque":"eleve","personnes_nombre":3,"close_le":null},
          {"id":"b","reference":"VIO-2","intitule":"Ancienne","connue_le":"2026-11-01T08:00:00Z","echeance_cnil_le":"2026-11-04T08:00:00Z","close_le":"2026-11-10T08:00:00Z"},
          {"id":"c","reference":"VIO-3","intitule":"Envoyée","connue_le":"2027-01-01T08:00:00Z","echeance_cnil_le":"2027-01-04T08:00:00Z","notifiee_cnil_le":"2027-01-02T08:00:00Z","close_le":null}]"""
        val l = ViolationsOuvertes.ouvertes(client(FauxServeur(mapOf("GET /rgpd/violations" to ReponseHttp(200, corps)))).violationsOuvertes())
        assertEquals(listOf("VIO-1", "VIO-3"), l.map { it.reference })
        assertEquals("Reste 10 h : notifier avant le 13/01 à 09:00", ViolationsOuvertes.horloge(l[0]))
        assertTrue(ViolationsOuvertes.urgent(l[0]))
        assertFalse(ViolationsOuvertes.urgent(l[1]))
        assertEquals("Notifiée à la CNIL le 02/01 à 09:00", ViolationsOuvertes.horloge(l[1]))
        assertTrue(ViolationsOuvertes.horloge(l[0].copy(enRetard = true)).startsWith("Délai de 72 h dépassé"))
    }

    @Test
    fun qui_voit_quoi() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(ConsultationsDossier.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(ConsultationsDossier.MODULE))
        assertFalse(Capacites.espacePour(me("direction"), emptyList()).contient(ViolationsOuvertes.MODULE))
        val droit = listOf(Droit("violations.gerer", "etablissement"))
        assertTrue(Capacites.espacePour(me("direction"), droit).contient(ViolationsOuvertes.MODULE))
    }
}
