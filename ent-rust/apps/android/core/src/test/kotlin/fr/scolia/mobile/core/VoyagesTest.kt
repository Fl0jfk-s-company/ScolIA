package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Voyages mobile (socle 42) : décodage du JSON du serveur, requêtes émises, règles d'écran. */
class VoyagesTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    @Test
    fun les_voyages_de_la_famille_decodent() = runTest {
        val s = FauxServeur(mapOf("GET /voyages/famille" to ReponseHttp(200,
            """[{"sortie_id":"s1","titre":"Londres","debut":"2027-03-10T06:00:00Z","fin":"2027-03-14T18:00:00Z","destination":"GB","destination_libelle":"Londres",
               "point_rendez_vous":"Parking du lycée","etat":"ouverte","enfant_prenom":"Léa","etat_participant":"bloque","champ_futur":1}]""")))
        val v = client(s).sortiesFamille().single()
        assertEquals("Londres", Voyages.lieu(v.destination, v.destinationLibelle))
                assertEquals("du 10/03/2027 au 14/03/2027", Voyages.periode(v.debut, v.fin))
        assertEquals("10/03/2027 à 6 h", Voyages.jourHeure(v.debut))
        assertEquals("Inscriptions ouvertes", Voyages.libelleEtat(v.etat))
    }

    @Test
    fun ma_part_et_mes_versements_decodent_et_se_lisent() = runTest {
        val s = FauxServeur(mapOf("GET /voyages/s1/argent/mes-versements" to ReponseHttp(200,
            """[{"participant_id":"p1","eleve_prenom":"Léa","compte_id":"c1","payeur":"Dupont","part_centimes":150050,"verse_centimes":50000,"aides_centimes":10000,"reste_centimes":90050,"etat":"en_cours",
               "echeances":[{"date":"2027-01-15","centimes":50000},{"date":"2027-02-15","centimes":40050}],
               "versements":[{"id":"v1","sens":"entrant","moyen":"virement","montant_centimes":50000,"date_valeur":"2026-12-01"}],"reports":[]}]""")))
        val p = client(s).partVoyage("s1").single()
        assertEquals("1 500,50 €", Voyages.euros(p.partCentimes))
        assertEquals("Reste 900,50 €", Voyages.libelleReste(p))
        assertEquals("2027-02-15", Voyages.prochaineEcheance(p, "2027-01-16")!!.date)
        assertEquals(90050, Voyages.resteAPayer(p))
        val solde = p.copy(resteCentimes = 0)
        assertEquals("Soldé", Voyages.libelleReste(solde))
        assertNull(Voyages.prochaineEcheance(solde, "2026-12-05"))
        assertEquals("Aucun montant dû", Voyages.libelleReste(p.copy(partCentimes = 0, resteCentimes = 0)))
        assertEquals("-12,05 €", Voyages.euros(-1205))
    }

    @Test
    fun le_journal_de_famille_montre_le_texte_et_compte_les_photos() = runTest {
        val s = FauxServeur(mapOf("GET /voyages/journal-famille" to ReponseHttp(200,
            """[{"sortie_id":"s1","titre":"Londres","debut":"2027-03-10T06:00:00Z","fin":"2027-03-14T18:00:00Z","auteur":"L'équipe du voyage",
               "publications":[{"id":"j1","type":"point","nature_point":"arrivee","texte":"Bien arrivés.","publiee_le":"2027-03-10T15:00:00Z",
                                "photos":[{"id":"ph1","nom":"a.jpg","taille":1200},{"id":"ph2","nom":"b.jpg","taille":900}]},
                               {"id":"j2","type":"texte","texte":"Visite du musée.","publiee_le":"2027-03-11T10:00:00Z","photos":[]}]}]""")))
        val j = client(s).journalVoyagesFamille().single()
        assertEquals("L'équipe du voyage", j.auteur)
        assertEquals("2 photos : à voir sur le web", Voyages.libellePhotos(j.publications[0]))
        assertNull(Voyages.libellePhotos(j.publications[1]))
    }

    @Test
    fun la_liste_et_le_detail_d_un_encadrant() = runTest {
        val s = FauxServeur(mapOf(
            "GET /voyages?mes=true&a_venir=true" to ReponseHttp(200,
                """[{"id":"s2","reference":"V-2","titre":"Rome","debut":"2027-04-01T06:00:00Z","fin":"2027-04-05T18:00:00Z","destination":"IT","destination_libelle":null,"nature":"voyage","forme":"x","etat":"prete","serie_id":null,
                   "porteur_nom":"Marie Martin","nb_inscrits":28,"acces_detail":true,"est_porteur":false},
                  {"id":"s1","reference":"V-1","titre":"Londres","debut":"2027-03-10T06:00:00Z","fin":"2027-03-14T18:00:00Z","destination":"GB","nature":"voyage","etat":"ouverte","acces_detail":true,"est_porteur":true}]"""),
            "GET /voyages/s1" to ReponseHttp(200,
                """{"sortie":{"id":"s1","annee_id":"a","reference":"V-1","titre":"Londres","objectifs":"Langue","destination":"GB","destination_libelle":"Londres","debut":"2027-03-10T06:00:00Z","fin":"2027-03-14T18:00:00Z",
                    "etat":"ouverte","point_rendez_vous":"Parking","consignes_transport":"Valise cabine","version":3,"places":30},
                   "porteur_nom":"Paul Durand","publics":[],"etapes":[],"encadrants":[{"id":"e1","agent_id":"g1","nom":"Martin","prenom":"Marie","role":"accompagnateur"}],
                   "nb_inscrits":28,"nb_desistes":1,"prochaine_etape":{},"audit":[],"acces":{"porteur":true,"encadrant":false,"detail":true,"modifier":true},"commandes":[]}"""),
        ))
        val c = client(s)
        val l = Voyages.mesVoyagesDabord(c.voyagesAVenir())
        assertEquals(listOf("s1", "s2"), l.map { it.id }, "celui que je porte d'abord")
        val d = c.detailVoyage("s1")
        assertEquals("Parking", d.sortie.pointRendezVous)
        assertEquals("Accompagnateur", Voyages.libelleRoleEncadrant(d.encadrants.single().role))
        assertEquals(28, d.nbInscrits)
        assertTrue(d.acces.porteur)
        assertFalse(d.acces.encadrant)
    }

    @Test
    fun les_voyages_se_montrent_aux_familles_et_au_personnel_autorise() {
        fun me(role: String, eleve: String? = null) = Me("u1", "x@y.fr", "e1", role, eleve)
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(Voyages.MODULE_MA_PART))
        assertTrue(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(Voyages.MODULE_MA_PART))
        assertTrue(Capacites.espacePour(me("prof"), listOf(Droit("voyages.annuaire", "etablissement"))).contient(Voyages.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("absences.lire", "mes_classes"))).contient(Voyages.MODULE))
        assertEquals("/voyages/", Voyages.PREFIXE_CHEMINS)
    }
}
