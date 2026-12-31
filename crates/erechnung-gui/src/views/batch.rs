//! `Batch Jobs` tab: full-width table of `BatchJob`s and last `BatchRun` status,
//! create/edit/toggle, and "Dry Run" / "Run Now" actions.

use erechnung_core::domain::{BatchRunStatus, BatchScheduleKind};
use iced::widget::{
    Space, button, checkbox, column, container, pick_list, row, scrollable, text, text_input,
};
use iced::{Alignment, Element, Length};

use crate::state::{ALL_SCHEDULE_KINDS, App, BatchFormField, Message};
use crate::style::{
    MUTED, PillTone, input_style, primary_button, subtle_button, surface_style, surface2_style,
};
use crate::views::{pill, section_heading};

#[derive(Debug, Clone, PartialEq, Eq)]
struct NamedId {
    id: i64,
    label: String,
}

impl std::fmt::Display for NamedId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ScheduleChoice(BatchScheduleKind);

impl std::fmt::Display for ScheduleChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(schedule_label(self.0))
    }
}

fn schedule_label(kind: BatchScheduleKind) -> &'static str {
    match kind {
        BatchScheduleKind::Monthly => "Monthly",
        BatchScheduleKind::Quarterly => "Quarterly",
        BatchScheduleKind::Manual => "Manual",
    }
}

pub fn view(app: &App) -> Element<'_, Message> {
    let run_controls = container(
        row![
            text("Target Period:").size(12).color(MUTED),
            text_input("YYYY-MM or YYYY-Q#", &app.batch_period_input)
                .on_input(Message::SetBatchPeriodKey)
                .style(input_style)
                .size(12)
                .width(Length::Fixed(140.0)),
            checkbox(app.batch_force)
                .label("Force re-run if period already succeeded")
                .on_toggle(Message::ToggleBatchForce)
                .size(15)
                .text_size(12),
            Space::new().width(Length::Fill),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding([8, 12])
    .width(Length::Fill)
    .style(surface_style);

    let mut table = column![
        container(
            row![
                text("BATCH JOB")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(3)),
                text("TEMPLATE")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(2)),
                text("SCHEDULE")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(1)),
                text("LAST RUN")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(3)),
                text("ENABLED")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(1)),
                text("ACTIONS")
                    .size(11)
                    .color(MUTED)
                    .width(Length::FillPortion(3)),
            ]
            .spacing(8)
        )
        .padding([7, 10])
        .style(surface2_style),
    ]
    .spacing(4);

    if app.batch_jobs.is_empty() {
        table = table.push(
            container(
                text("No BatchJobs configured. Create an InvoiceTemplate first, then add a BatchJob below.")
                    .size(12)
                    .color(MUTED),
            )
            .padding(12)
            .width(Length::Fill)
            .style(surface_style),
        );
    } else {
        for job in &app.batch_jobs {
            let tpl_name = app
                .templates
                .iter()
                .find(|t| t.id == job.template_id)
                .map(|t| t.name.as_str())
                .unwrap_or("-");
            let last_run_el: Element<'_, Message> = match app.latest_batch_runs.get(&job.id) {
                Some(run) => {
                    let tone = match run.status {
                        BatchRunStatus::Succeeded => PillTone::Ok,
                        BatchRunStatus::Failed => PillTone::Err,
                        BatchRunStatus::Running => PillTone::Info,
                        BatchRunStatus::Skipped => PillTone::Warn,
                    };
                    row![
                        pill(run.status.as_str(), tone),
                        text(&run.period_key).size(11).color(MUTED),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center)
                    .into()
                }
                None => text("Never run").size(11).color(MUTED).into(),
            };

            table = table.push(
                container(
                    row![
                        text(&job.name).size(12).width(Length::FillPortion(3)),
                        text(tpl_name).size(12).width(Length::FillPortion(2)),
                        text(schedule_label(job.schedule_kind))
                            .size(12)
                            .width(Length::FillPortion(1)),
                        container(last_run_el).width(Length::FillPortion(3)),
                        container(
                            checkbox(job.enabled)
                                .on_toggle(move |v| Message::ToggleBatchJobEnabled(job.id, v))
                                .size(15)
                        )
                        .width(Length::FillPortion(1)),
                        row![
                            button(text("Dry Run").size(11))
                                .padding([3, 7])
                                .style(subtle_button(false))
                                .on_press(Message::DryRunBatchJob(job.id)),
                            button(text("Run Now").size(11))
                                .padding([3, 7])
                                .style(primary_button)
                                .on_press(Message::RunBatchJobNow(job.id)),
                            button(text("Edit").size(11))
                                .padding([3, 7])
                                .style(subtle_button(false))
                                .on_press(Message::EditBatchJob(Some(job.id))),
                        ]
                        .spacing(4)
                        .width(Length::FillPortion(3)),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .padding([7, 10])
                .width(Length::Fill)
                .style(surface_style),
            );
        }
    }

    let mut content = column![run_controls, table].spacing(14).width(Length::Fill);

    if let Some(report) = &app.last_batch_report {
        let tone = if report.ok {
            PillTone::Ok
        } else if report.skipped {
            PillTone::Warn
        } else {
            PillTone::Err
        };
        let label = if report.dry_run {
            "DRY RUN"
        } else if report.skipped {
            "SKIPPED"
        } else {
            "RUN NOW"
        };
        content = content.push(
            container(
                row![
                    pill(label, tone),
                    text(format!(
                        "{} [{}]: {}",
                        report.job_name, report.period_key, report.summary
                    ))
                    .size(12),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            )
            .padding(10)
            .width(Length::Fill)
            .style(surface2_style),
        );
    }

    let tpl_opts: Vec<NamedId> = app
        .templates
        .iter()
        .map(|t| NamedId {
            id: t.id,
            label: t.name.clone(),
        })
        .collect();
    let sel_tpl = app
        .batch_job_form
        .template_id
        .and_then(|id| tpl_opts.iter().find(|o| o.id == id).cloned());

    let f = &app.batch_job_form;
    let form = container(
        column![
            row![
                section_heading(if f.editing_id.is_some() {
                    "EDIT BATCH JOB"
                } else {
                    "NEW BATCH JOB"
                }),
                Space::new().width(Length::Fill),
                button(text("Clear Form").size(11))
                    .padding([3, 8])
                    .style(subtle_button(false))
                    .on_press(Message::EditBatchJob(None)),
            ]
            .align_y(Alignment::Center),
            row![
                text_input("BatchJob name*", &f.name)
                    .on_input(|v| Message::UpdateBatchJobForm(BatchFormField::Name(v)))
                    .style(input_style)
                    .size(12)
                    .width(Length::FillPortion(2)),
                pick_list(tpl_opts, sel_tpl, |n| {
                    Message::UpdateBatchJobForm(BatchFormField::TemplateId(n.id))
                })
                .placeholder("Select InvoiceTemplate...")
                .width(Length::FillPortion(2)),
                pick_list(
                    ALL_SCHEDULE_KINDS.map(ScheduleChoice),
                    Some(ScheduleChoice(f.schedule_kind)),
                    |k| Message::UpdateBatchJobForm(BatchFormField::ScheduleKind(k.0))
                )
                .width(Length::FillPortion(1)),
            ]
            .spacing(8),
            row![
                text_input("Default Quantity override (optional)", &f.default_quantity)
                    .on_input(|v| Message::UpdateBatchJobForm(BatchFormField::DefaultQuantity(v)))
                    .style(input_style)
                    .size(12)
                    .width(Length::FillPortion(1)),
                text_input("Output Dir override (optional)", &f.output_dir_override)
                    .on_input(|v| {
                        Message::UpdateBatchJobForm(BatchFormField::OutputDirOverride(v))
                    })
                    .style(input_style)
                    .size(12)
                    .width(Length::FillPortion(2)),
            ]
            .spacing(8),
            row![
                checkbox(f.enabled)
                    .label("Enabled")
                    .on_toggle(|v| Message::UpdateBatchJobForm(BatchFormField::Enabled(v)))
                    .size(15)
                    .text_size(12),
                Space::new().width(Length::Fill),
                button(text("Save BatchJob").size(12))
                    .padding([6, 14])
                    .style(primary_button)
                    .on_press(Message::SaveBatchJob),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(8),
    )
    .padding(14)
    .width(Length::Fill)
    .style(surface_style);

    content = content.push(form);

    scrollable(container(content).padding(20).width(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
